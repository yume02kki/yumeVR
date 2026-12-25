//! Decompresses the PC's video with the Quest's own video chip.

use ndk::hardware_buffer::HardwareBufferUsage;
use ndk::media::image_reader::{AcquireResult, Image, ImageFormat, ImageReader};
use ndk::media::media_codec::{
    DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection,
};
use ndk::media::media_format::MediaFormat;
use std::collections::VecDeque;
use std::error::Error;
use std::time::Duration;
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
            frames_dropped: 0,
        })
    }

    pub fn add(&mut self, counter: u32, frame: &VideoFrame) -> Result<(), Box<dyn Error>> {
        if !self.comes_after_the_newest(counter) {
            return Ok(());
        }
        self.newest_counter = Some(counter);
        let DequeuedInputBufferResult::Buffer(mut input) =
            self.chip.dequeue_input_buffer(DONT_WAIT)?
        else {
            return self.drop_a_frame("the chip is busy");
        };
        let room = input.buffer_mut();
        if frame.h264.len() > room.len() {
            return self.drop_a_frame("it is too big");
        }
        for (slot, byte) in room.iter_mut().zip(&frame.h264) {
            slot.write(*byte);
        }
        self.heads.push_back((counter, frame.head_pose));
        if self.heads.len() > FRAMES_REMEMBERED {
            self.heads.pop_front();
        }
        // The chip hands this number back with the finished picture, so we know which frame it is.
        let label = u64::from(counter);
        self.chip
            .queue_input_buffer(input, 0, frame.h264.len(), label, 0)?;
        Ok(())
    }

    /// None when nothing new has finished since the last call.
    pub fn newest_picture(&mut self) -> Result<Option<DecodedPicture>, Box<dyn Error>> {
        self.send_finished_pictures_to_the_reader()?;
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
        loop {
            match self.chip.dequeue_output_buffer(DONT_WAIT)? {
                DequeuedOutputBufferInfoResult::Buffer(output) => {
                    self.chip.release_output_buffer(output, true)?;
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

    fn drop_a_frame(&mut self, why: &str) -> Result<(), Box<dyn Error>> {
        self.frames_dropped += 1;
        if self.frames_dropped.is_power_of_two() {
            println!("dropped video frame {}: {why}", self.frames_dropped);
        }
        Ok(())
    }
}
