use crate::test_picture::test_picture;
use std::time::Instant;
use yume_common::{PcTime, Pose};
use yume_protocol::VideoFrame;
use yume_video::{CardEncoder, EncodedFrame, Encoder, EncoderSettings, Picture, VideoError};

pub const FRAMES_PER_SECOND: u64 = 90;

const NANOS_BETWEEN_FRAMES: u64 = 1_000_000_000 / FRAMES_PER_SECOND;
/// A game's frame goes out as soon as it comes, but not sooner than this after the one before.
const SHORTEST_NANOS_BETWEEN_GAME_FRAMES: u64 = NANOS_BETWEEN_FRAMES / 2;
/// A game that takes longer than this for a frame is shown again as it was, so the menu keeps moving.
const LONGEST_NANOS_WITHOUT_A_FRAME: u64 = 3 * NANOS_BETWEEN_FRAMES;

const SETTINGS: EncoderSettings = EncoderSettings {
    bits_per_second: 5_000_000,
    frames_per_second: FRAMES_PER_SECOND as f32,
    frames_between_keyframes: FRAMES_PER_SECOND as u32,
};

pub const HMD_PICTURE_WIDTH: u32 = 3664;
pub const HMD_PICTURE_HEIGHT: u32 = 1920;
pub const CARD_SETTINGS: EncoderSettings = EncoderSettings {
    bits_per_second: 50_000_000,
    frames_per_second: FRAMES_PER_SECOND as f32,
    frames_between_keyframes: FRAMES_PER_SECOND as u32 * 2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Pictures,
    TheCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoStatus {
    pub frames_sent: u64,
    pub draw_nanos: u64,
    pub encode_nanos: u64,
    pub send_nanos: u64,
}

pub struct VideoStream {
    encoder: Encoder,
    card_encoder: Option<CardEncoder>,
    last_source: Source,
    next_frame_due: PcTime,
    newest_frame_made: Option<PcTime>,
    status: VideoStatus,
}

impl VideoStream {
    pub fn new() -> Result<VideoStream, VideoError> {
        Ok(VideoStream {
            encoder: Encoder::new(SETTINGS)?,
            card_encoder: None,
            last_source: Source::Pictures,
            next_frame_due: PcTime::from_nanos(0),
            newest_frame_made: None,
            status: VideoStatus {
                frames_sent: 0,
                draw_nanos: 0,
                encode_nanos: 0,
                send_nanos: 0,
            },
        })
    }

    pub fn status(&self) -> VideoStatus {
        self.status
    }

    pub fn use_card_encoder(&mut self, card_encoder: CardEncoder) {
        self.card_encoder = Some(card_encoder);
    }

    pub fn stop_using_the_card_encoder(&mut self) {
        self.card_encoder = None;
    }

    pub fn request_keyframe(&mut self) {
        self.encoder.request_keyframe();
        if let Some(card_encoder) = &mut self.card_encoder {
            card_encoder.request_keyframe();
        }
    }

    pub fn is_time_for_a_frame(&self, now: PcTime) -> bool {
        now >= self.next_frame_due
    }

    pub fn has_room_for_a_game_frame(&self, now: PcTime) -> bool {
        self.nanos_since_the_newest_frame(now) >= SHORTEST_NANOS_BETWEEN_GAME_FRAMES
    }

    pub fn has_waited_long_for_the_game(&self, now: PcTime) -> bool {
        self.nanos_since_the_newest_frame(now) >= LONGEST_NANOS_WITHOUT_A_FRAME
    }

    fn nanos_since_the_newest_frame(&self, now: PcTime) -> u64 {
        match self.newest_frame_made {
            Some(made) => now.as_nanos().saturating_sub(made.as_nanos()),
            None => u64::MAX,
        }
    }

    pub fn next_frame(&mut self, head: Pose, now: PcTime) -> Result<VideoFrame, VideoError> {
        let draw_started = Instant::now();
        let picture = test_picture(&head);
        let draw_nanos = nanos_between(draw_started, Instant::now());
        self.encode_frame(&picture, head, draw_nanos, now)
    }

    pub fn encode_frame(
        &mut self,
        picture: &Picture,
        head: Pose,
        draw_nanos: u64,
        now: PcTime,
    ) -> Result<VideoFrame, VideoError> {
        if self.last_source != Source::Pictures {
            self.encoder.request_keyframe();
        }
        self.last_source = Source::Pictures;
        let encode_started = Instant::now();
        let encoded = self.encoder.encode(picture)?;
        Ok(self.finish_frame(encoded, head, draw_nanos, encode_started, now))
    }

    pub fn encode_card_frame(
        &mut self,
        head: Pose,
        draw_nanos: u64,
        now: PcTime,
    ) -> Result<VideoFrame, VideoError> {
        let Some(card_encoder) = &mut self.card_encoder else {
            let why = String::from("there is no card encoder");
            return Err(VideoError::NoCardEncoder(why));
        };
        if self.last_source != Source::TheCard {
            card_encoder.request_keyframe();
        }
        self.last_source = Source::TheCard;
        let encode_started = Instant::now();
        let encoded = card_encoder.encode_card_picture()?;
        Ok(self.finish_frame(encoded, head, draw_nanos, encode_started, now))
    }

    fn finish_frame(
        &mut self,
        encoded: EncodedFrame,
        head: Pose,
        draw_nanos: u64,
        encode_started: Instant,
        now: PcTime,
    ) -> VideoFrame {
        self.status.draw_nanos = draw_nanos;
        self.status.encode_nanos = nanos_between(encode_started, Instant::now());
        self.plan_the_frame_after(now);
        self.newest_frame_made = Some(now);
        VideoFrame {
            head_pose: head,
            h264: encoded.h264,
        }
    }

    pub fn note_frame_sent(&mut self, send_nanos: u64) {
        self.status.frames_sent += 1;
        self.status.send_nanos = send_nanos;
    }

    fn plan_the_frame_after(&mut self, now: PcTime) {
        let on_schedule = self.next_frame_due.as_nanos() + NANOS_BETWEEN_FRAMES;
        let from_now = now.as_nanos() + NANOS_BETWEEN_FRAMES;
        if on_schedule > now.as_nanos() {
            self.next_frame_due = PcTime::from_nanos(on_schedule);
        } else {
            self.next_frame_due = PcTime::from_nanos(from_now);
        }
    }
}

pub fn nanos_between(earlier: Instant, later: Instant) -> u64 {
    later.duration_since(earlier).as_nanos() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_video::Decoder;

    fn at(nanos: u64) -> PcTime {
        PcTime::from_nanos(nanos)
    }

    #[test]
    fn the_first_frame_is_due_straight_away() {
        let stream = VideoStream::new().unwrap();

        assert!(stream.is_time_for_a_frame(at(0)));
    }

    #[test]
    fn the_next_frame_is_due_one_ninetieth_of_a_second_later() {
        let mut stream = VideoStream::new().unwrap();
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();

        assert!(!stream.is_time_for_a_frame(at(NANOS_BETWEEN_FRAMES - 1)));
        assert!(stream.is_time_for_a_frame(at(NANOS_BETWEEN_FRAMES)));
    }

    #[test]
    fn after_a_long_pause_it_does_not_send_a_burst_to_catch_up() {
        let mut stream = VideoStream::new().unwrap();
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();
        let much_later = 5_000_000_000;

        stream.next_frame(Pose::IDENTITY, at(much_later)).unwrap();

        assert!(!stream.is_time_for_a_frame(at(much_later + 1)));
        assert!(stream.is_time_for_a_frame(at(much_later + NANOS_BETWEEN_FRAMES)));
    }

    #[test]
    fn a_game_frame_can_go_out_half_a_frame_after_the_one_before() {
        let mut stream = VideoStream::new().unwrap();
        assert!(stream.has_room_for_a_game_frame(at(0)));
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();

        assert!(!stream.has_room_for_a_game_frame(at(NANOS_BETWEEN_FRAMES / 2 - 1)));
        assert!(stream.has_room_for_a_game_frame(at(NANOS_BETWEEN_FRAMES / 2)));
    }

    #[test]
    fn a_slow_game_is_waited_for_three_frames_long() {
        let mut stream = VideoStream::new().unwrap();
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();

        assert!(!stream.has_waited_long_for_the_game(at(3 * NANOS_BETWEEN_FRAMES - 1)));
        assert!(stream.has_waited_long_for_the_game(at(3 * NANOS_BETWEEN_FRAMES)));
    }

    #[test]
    fn a_frame_carries_the_head_pose_it_was_drawn_for() {
        let mut stream = VideoStream::new().unwrap();
        let mut head = Pose::IDENTITY;
        head.position.x = 0.25;

        let frame = stream.next_frame(head, at(0)).unwrap();

        assert_eq!(frame.head_pose, head);
    }

    #[test]
    fn a_frame_decodes_to_a_picture_close_to_the_one_drawn() {
        let mut stream = VideoStream::new().unwrap();
        let frame = stream.next_frame(Pose::IDENTITY, at(0)).unwrap();

        let rebuilt = Decoder::new()
            .unwrap()
            .decode(&frame.h264)
            .unwrap()
            .unwrap();

        let drawn = test_picture(&Pose::IDENTITY);
        assert!(drawn.average_difference(&rebuilt).unwrap() < 4.0);
    }

    #[test]
    fn a_requested_keyframe_can_start_a_new_decoder() {
        let mut stream = VideoStream::new().unwrap();
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();
        stream.next_frame(Pose::IDENTITY, at(1)).unwrap();

        stream.request_keyframe();
        let frame = stream.next_frame(Pose::IDENTITY, at(2)).unwrap();

        let decoded = Decoder::new().unwrap().decode(&frame.h264).unwrap();
        assert!(decoded.is_some());
    }

    fn card_picture_of(compositor: &yume_compositor::Compositor) -> yume_video::CardPicture {
        let frame = compositor.share_frame().unwrap();
        yume_video::CardPicture {
            width: frame.width,
            height: frame.height,
            vulkan_format: frame.vulkan_format,
            memory_size: frame.memory_size,
            memory_type: frame.memory_type,
            card: frame.card,
            file: frame.file,
        }
    }

    #[test]
    fn a_frame_merged_on_the_card_is_encoded_there_and_can_be_decoded() {
        const WIDTH: usize = 640;
        const HEIGHT: usize = 368;
        let Ok(mut compositor) = yume_compositor::Compositor::new(WIDTH as u32, HEIGHT as u32)
        else {
            println!("skipped: Vulkan did not start");
            return;
        };
        let picture = card_picture_of(&compositor);
        let card_encoder = match CardEncoder::for_card_picture(CARD_SETTINGS, picture) {
            Ok(card_encoder) => card_encoder,
            Err(error) => {
                println!("skipped: {error:?}");
                return;
            }
        };
        let mut stream = VideoStream::new().unwrap();
        stream.use_card_encoder(card_encoder);
        let mut decoder = Decoder::new().unwrap();
        let black = Picture::new(WIDTH, HEIGHT, vec![0; WIDTH * HEIGHT * 3]).unwrap();

        for frame_number in 0..3 {
            compositor.merge_for_the_encoder(&[], &[]).unwrap();
            let now = at(frame_number * NANOS_BETWEEN_FRAMES);
            let frame = stream.encode_card_frame(Pose::IDENTITY, 0, now).unwrap();
            let decoded = decoder.decode(&frame.h264).unwrap().unwrap();

            assert!(black.average_difference(&decoded).unwrap() < 2.0);
        }
    }

    #[test]
    fn switching_between_the_card_and_pictures_starts_with_a_keyframe() {
        let mut stream = VideoStream::new().unwrap();
        let mut decoder = Decoder::new().unwrap();
        stream.next_frame(Pose::IDENTITY, at(0)).unwrap();
        stream.next_frame(Pose::IDENTITY, at(1)).unwrap();
        stream.last_source = Source::TheCard;

        let frame = stream.next_frame(Pose::IDENTITY, at(2)).unwrap();

        assert!(decoder.decode(&frame.h264).unwrap().is_some());
    }

    #[test]
    fn without_a_card_encoder_a_card_frame_is_refused() {
        let mut stream = VideoStream::new().unwrap();

        let outcome = stream.encode_card_frame(Pose::IDENTITY, 0, at(0));

        assert!(matches!(outcome, Err(VideoError::NoCardEncoder(_))));
    }
}
