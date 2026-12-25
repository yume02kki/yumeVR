//! Decompresses the PC's video with the Quest's own video chip.

use ndk::hardware_buffer::HardwareBufferUsage;
use ndk::media::image_reader::{AcquireResult, Image, ImageFormat, ImageReader};
use ndk::media::media_codec::{
    DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection,
};
use ndk::media::media_format::MediaFormat;
use std::collections::VecDeque;
use std::error::Error;
use std::time::{Duration, Instant};
use yume_common::Pose;
use yume_protocol::VideoFrame;

const H264: &str = "video/avc";
/// Only a first guess. The chip reads the real size from the video itself.
const WIDTH_GUESS: i32 = 3664;
const HEIGHT_GUESS: i32 = 1920;
/// One is on show, and the reader needs spare ones to hand over the newest.
const IMAGES_HELD_AT_ONCE: i32 = 4;
const FRAMES_REMEMBERED: usize = 64;
const DONT_WAIT: Duration = Duration::ZERO;
/// How long to wait for a picture the chip is still working on, so it is shown one frame sooner.
const WAIT_FOR_THE_CHIP: Duration = Duration::from_millis(8);
/// More frames than this waiting for the chip means it cannot keep up.
const MOST_FRAMES_WAITING: usize = 4;
/// A keyframe starts with the video's settings. In H.264 those are a part of this kind.
const SETTINGS_PART: u8 = 7;
const PART_KIND_BITS: u8 = 0x1F;
const BYTES_SEARCHED_FOR_SETTINGS: usize = 64;
/// A counter this far behind the newest means the PC started again.
const A_RESTART_IS_THIS_FAR_BACK: u32 = 1000;
const NANOS_PER_MICRO: i64 = 1000;

pub struct Decoder {
    chip: MediaCodec,
    /// The chip puts finished pictures here, still in the GPU's memory.
    pictures: ImageReader,
    /// Which head position each frame was drawn for, by the frame's counter.
    heads: VecDeque<(u32, Pose)>,
    newest_counter: Option<u32>,
    /// Frames the chip had no room for yet, oldest first.
    waiting: VecDeque<(u32, VideoFrame)>,
    /// A frame builds on the one before it. After a dropped one, only a keyframe looks right.
    needs_a_keyframe: bool,
    frames_in_the_chip: u32,
    frames_dropped: u64,
}

/// A decompressed picture with both eyes side by side.
pub struct DecodedPicture {
    pub image: Image,
    /// Where the head was when the PC drew it.
    pub head: Pose,
}

impl Decoder {
    pub fn new() -> Result<Decoder, Box<dyn Error>> {
        let pictures = ImageReader::new_with_usage(
            WIDTH_GUESS,
            HEIGHT_GUESS,
            ImageFormat::PRIVATE,
            HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            IMAGES_HELD_AT_ONCE,
        )?;
        let chip = MediaCodec::from_decoder_type(H264).ok_or("the Quest has no H.264 decoder")?;
        let mut format = MediaFormat::new();
        format.set_str("mime", H264);
        format.set_i32("width", WIDTH_GUESS);
        format.set_i32("height", HEIGHT_GUESS);
        // Without these the chip holds pictures back to put them in order, which we never need.
        format.set_i32("low-latency", 1);
        format.set_i32("vendor.qti-ext-dec-low-latency.enable", 1);
        format.set_i32("priority", 0);
        format.set_i32("vendor.qti-ext-dec-picture-order.enable", 1);
        format.set_i32("operating-rate", i32::from(i16::MAX));
        chip.configure(
            &format,
            Some(&pictures.window()?),
            MediaCodecDirection::Decoder,
        )?;
        chip.start()?;
        Ok(Decoder {
            chip,
            pictures,
            heads: VecDeque::new(),
            newest_counter: None,
            waiting: VecDeque::new(),
            needs_a_keyframe: false,
            frames_in_the_chip: 0,
            frames_dropped: 0,
        })
    }

    pub fn add(&mut self, counter: u32, frame: VideoFrame) -> Result<(), Box<dyn Error>> {
        if !self.comes_after_the_newest(counter) {
            return Ok(());
        }
        self.newest_counter = Some(counter);
        if is_keyframe(&frame.h264) {
            self.frames_dropped += self.waiting.len() as u64;
            self.waiting.clear();
            self.needs_a_keyframe = false;
        }
        if self.needs_a_keyframe {
            return Ok(());
        }
        self.waiting.push_back((counter, frame));
        if self.waiting.len() > MOST_FRAMES_WAITING {
            self.drop_the_waiting_frames("the chip is too slow");
        }
        self.feed_the_chip()
    }

    pub fn a_frame_was_lost(&mut self) {
        self.drop_the_waiting_frames("a frame was lost on the way");
    }

    pub fn wants_a_whole_picture(&self) -> bool {
        self.needs_a_keyframe
    }

    fn feed_the_chip(&mut self) -> Result<(), Box<dyn Error>> {
        while let Some((counter, frame)) = self.waiting.front() {
            let DequeuedInputBufferResult::Buffer(mut input) =
                self.chip.dequeue_input_buffer(DONT_WAIT)?
            else {
                return Ok(());
            };
            let room = input.buffer_mut();
            let length = frame.h264.len().min(room.len());
            let fits = length == frame.h264.len();
            for (slot, byte) in room.iter_mut().zip(&frame.h264) {
                slot.write(*byte);
            }
            self.heads.push_back((*counter, frame.head_pose));
            if self.heads.len() > FRAMES_REMEMBERED {
                self.heads.pop_front();
            }
            // The chip hands this number back with the finished picture, so we know which frame it is.
            let label = u64::from(*counter);
            self.chip.queue_input_buffer(input, 0, length, label, 0)?;
            self.frames_in_the_chip += 1;
            self.waiting.pop_front();
            if !fits {
                self.drop_the_waiting_frames("a frame is too big");
            }
        }
        Ok(())
    }

    /// None when nothing new has finished since the last call.
    pub fn newest_picture(&mut self) -> Result<Option<DecodedPicture>, Box<dyn Error>> {
        self.send_finished_pictures_to_the_reader()?;
        self.feed_the_chip()?;
        let AcquireResult::Image(image) = self.pictures.acquire_latest_image()? else {
            return Ok(None);
        };
        let counter = (image.timestamp()? / NANOS_PER_MICRO) as u32;
        let Some((_, head)) = self.heads.iter().find(|(known, _)| *known == counter) else {
            return Ok(None);
        };
        Ok(Some(DecodedPicture { image, head: *head }))
    }

    fn send_finished_pictures_to_the_reader(&mut self) -> Result<(), Box<dyn Error>> {
        let give_up_at = Instant::now() + WAIT_FOR_THE_CHIP;
        loop {
            let patience = match self.frames_in_the_chip {
                0 => DONT_WAIT,
                _ => give_up_at.saturating_duration_since(Instant::now()),
            };
            match self.chip.dequeue_output_buffer(patience)? {
                DequeuedOutputBufferInfoResult::Buffer(output) => {
                    self.chip.release_output_buffer(output, true)?;
                    self.frames_in_the_chip = self.frames_in_the_chip.saturating_sub(1);
                }
                DequeuedOutputBufferInfoResult::TryAgainLater => return Ok(()),
                DequeuedOutputBufferInfoResult::OutputFormatChanged => {
                    println!("the video is now {}", self.chip.output_format());
                }
                DequeuedOutputBufferInfoResult::OutputBuffersChanged => {}
            }
        }
    }

    fn comes_after_the_newest(&self, counter: u32) -> bool {
        match self.newest_counter {
            Some(newest) => counter > newest || newest - counter > A_RESTART_IS_THIS_FAR_BACK,
            None => true,
        }
    }

    fn drop_the_waiting_frames(&mut self, why: &str) {
        self.frames_dropped += self.waiting.len() as u64;
        self.waiting.clear();
        self.needs_a_keyframe = true;
        println!(
            "{why}: waiting for the next whole picture, {} frames dropped so far",
            self.frames_dropped
        );
    }
}

/// Every part of an H.264 frame starts with 0 0 1, and the next byte says what kind it is.
fn is_keyframe(h264: &[u8]) -> bool {
    let start = &h264[..h264.len().min(BYTES_SEARCHED_FOR_SETTINGS)];
    start
        .windows(4)
        .any(|bytes| bytes[..3] == [0, 0, 1] && bytes[3] & PART_KIND_BITS == SETTINGS_PART)
}
