use crate::movement::{
    POSES_PER_SECOND, head_pose_at, left_hand_pose_at, right_grip_at, right_hand_pose_at,
};
use crate::sound::MockSound;
use yume_audio::{AudioError, Sound};
use yume_common::{ControllerState, HmdTime};
use yume_net::{Connection, NetError};
use yume_protocol::{DeviceStatus, Message, PoseMessage, Received};
use yume_video::{Decoder, Picture, VideoError};

const NANOS_BETWEEN_POSES: u64 = 1_000_000_000 / POSES_PER_SECOND;

#[derive(Debug)]
pub enum MockError {
    Video(VideoError),
    Audio(AudioError),
}

pub struct Mock {
    connection: Connection,
    sound: MockSound,
    mic_pieces_sent: u64,
    decoder: Decoder,
    poses_sent: u64,
    first_pose_time: Option<HmdTime>,
    newest_frame_counter: Option<u32>,
    newest_picture: Option<Picture>,
    pictures_shown: u64,
    broken_frames: u64,
    vibrations: u64,
}

impl Mock {
    pub fn new(connection: Connection) -> Result<Mock, MockError> {
        Ok(Mock {
            connection,
            sound: MockSound::new().map_err(MockError::Audio)?,
            mic_pieces_sent: 0,
            decoder: Decoder::new().map_err(MockError::Video)?,
            poses_sent: 0,
            first_pose_time: None,
            newest_frame_counter: None,
            newest_picture: None,
            pictures_shown: 0,
            broken_frames: 0,
            vibrations: 0,
        })
    }

    pub fn step(&mut self, now: HmdTime) -> Result<(), NetError> {
        if !self.is_connected(now) {
            self.newest_frame_counter = None;
        }
        self.receive_everything(now)?;
        if self.is_time_for_a_pose(now) {
            self.send_next_pose(now)?;
        }
        for _ in 0..self.sound.pieces_due(now.as_nanos()) {
            self.sound.play_next_piece();
            self.send_mic_piece(now)?;
        }
        Ok(())
    }

    pub fn speak(&mut self, sound: &Sound) {
        self.sound.speak(sound);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.sound.set_muted(muted);
    }

    pub fn sound(&self) -> &MockSound {
        &self.sound
    }

    pub fn mic_pieces_sent(&self) -> u64 {
        self.mic_pieces_sent
    }

    fn send_mic_piece(&mut self, now: HmdTime) -> Result<(), NetError> {
        let Some(opus) = self.sound.next_mic_piece() else {
            return Ok(());
        };
        let message = Message::MicSound { opus };
        self.connection.send(&message, now.as_nanos())?;
        self.mic_pieces_sent += 1;
        Ok(())
    }

    pub fn is_connected(&self, now: HmdTime) -> bool {
        self.connection.is_connected(now.as_nanos())
    }

    pub fn poses_sent(&self) -> u64 {
        self.poses_sent
    }

    pub fn pictures_shown(&self) -> u64 {
        self.pictures_shown
    }

    pub fn broken_frames(&self) -> u64 {
        self.broken_frames
    }

    pub fn vibrations(&self) -> u64 {
        self.vibrations
    }

    pub fn incomplete_frames(&self) -> u64 {
        self.connection.incomplete_messages()
    }

    pub fn newest_picture(&self) -> Option<&Picture> {
        self.newest_picture.as_ref()
    }

    fn receive_everything(&mut self, now: HmdTime) -> Result<(), NetError> {
        loop {
            match self.connection.poll(now.as_nanos()) {
                Ok(Some(received)) => self.handle(received),
                Ok(None) => return Ok(()),
                Err(NetError::BadPacket(_)) => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn handle(&mut self, received: Received) {
        if let Message::Vibration(_) = received.message {
            self.vibrations += 1;
            return;
        }
        if let Message::GameSound { opus } = received.message {
            self.sound.add_game_sound(opus);
            return;
        }
        let Message::VideoFrame(frame) = received.message else {
            return;
        };
        if let Some(newest_counter) = self.newest_frame_counter
            && received.counter <= newest_counter
        {
            return;
        }
        self.newest_frame_counter = Some(received.counter);
        match self.decoder.decode(&frame.h264) {
            Ok(Some(picture)) => {
                self.newest_picture = Some(picture);
                self.pictures_shown += 1;
            }
            Ok(None) => {}
            Err(_) => self.broken_frames += 1,
        }
    }

    fn is_time_for_a_pose(&self, now: HmdTime) -> bool {
        match self.first_pose_time {
            Some(first_pose_time) => {
                let poses_due = now.nanos_since(first_pose_time) / NANOS_BETWEEN_POSES + 1;
                self.poses_sent < poses_due
            }
            None => true,
        }
    }

    fn send_device_status(&mut self, now: HmdTime) -> Result<(), NetError> {
        let status = DeviceStatus {
            head_battery: Some(82),
            left_battery: Some(64),
            right_battery: Some(71),
            name: String::from("yume-mock"),
        };
        let message = Message::DeviceStatus(status);
        self.connection.send(&message, now.as_nanos())
    }

    fn send_next_pose(&mut self, now: HmdTime) -> Result<(), NetError> {
        let mut right_input = ControllerState::RELEASED;
        right_input.grip = right_grip_at(self.poses_sent);
        let pose = PoseMessage {
            left_input: ControllerState::RELEASED,
            right_input,
            head: Some(head_pose_at(self.poses_sent)),
            left_controller: Some(left_hand_pose_at(self.poses_sent)),
            right_controller: Some(right_hand_pose_at(self.poses_sent)),
        };
        self.connection.send(&Message::Pose(pose), now.as_nanos())?;
        if self.poses_sent.is_multiple_of(POSES_PER_SECOND) {
            self.send_device_status(now)?;
        }
        self.poses_sent += 1;
        if self.first_pose_time.is_none() {
            self.first_pose_time = Some(now);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::Pose;
    use yume_net::FakeNetwork;
    use yume_protocol::{VideoFrame, split_into_packets};
    use yume_video::{Encoder, EncoderSettings};

    const WIDTH: usize = 320;
    const HEIGHT: usize = 240;
    const FRAMES_BETWEEN_KEYFRAMES: u32 = 30;
    const CLOSE_ENOUGH: f64 = 4.0;

    fn at(nanos: u64) -> HmdTime {
        HmdTime::from_nanos(nanos)
    }

    fn mock_and_pc_on(network: &FakeNetwork) -> (Mock, Connection) {
        let (first, second) = network.links();
        let mock = Mock::new(Connection::new(Box::new(first))).unwrap();
        (mock, Connection::new(Box::new(second)))
    }

    fn mock_and_pc() -> (Mock, Connection) {
        mock_and_pc_on(&FakeNetwork::new())
    }

    fn heads_received_by(pc: &mut Connection) -> Vec<Pose> {
        let mut heads = Vec::new();
        while let Some(received) = pc.poll(0).unwrap() {
            if let Message::Pose(pose) = received.message {
                heads.push(pose.head.unwrap());
            }
        }
        heads
    }

    fn new_encoder() -> Encoder {
        Encoder::new(EncoderSettings {
            bits_per_second: 2_000_000,
            frames_per_second: 30.0,
            frames_between_keyframes: FRAMES_BETWEEN_KEYFRAMES,
        })
        .unwrap()
    }

    fn moving_picture(frame_number: usize) -> Picture {
        let mut rgb = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let shifted_x = (x + frame_number * 4) % WIDTH;
                rgb.push((shifted_x * 255 / WIDTH) as u8);
                rgb.push((y * 255 / HEIGHT) as u8);
                rgb.push(128);
            }
        }
        Picture::new(WIDTH, HEIGHT, rgb).unwrap()
    }

    fn video_message(encoder: &mut Encoder, frame_number: usize) -> Message {
        let encoded = encoder.encode(&moving_picture(frame_number)).unwrap();
        Message::VideoFrame(VideoFrame {
            head_pose: Pose::IDENTITY,
            h264: encoded.h264,
        })
    }

    fn difference_from_shown(mock: &Mock, frame_number: usize) -> f64 {
        let shown = mock.newest_picture().unwrap();
        moving_picture(frame_number)
            .average_difference(shown)
            .unwrap()
    }

    #[test]
    fn a_pose_reaches_the_pc() {
        let (mut mock, mut pc) = mock_and_pc();

        mock.step(at(0)).unwrap();

        assert_eq!(heads_received_by(&mut pc), [head_pose_at(0)]);
    }

    #[test]
    fn poses_go_out_ninety_times_a_second() {
        let (mut mock, mut pc) = mock_and_pc();

        for millisecond in 0..1000 {
            mock.step(at(millisecond * 1_000_000)).unwrap();
        }

        assert_eq!(mock.poses_sent(), 90);
        assert_eq!(heads_received_by(&mut pc).len(), 90);
    }

    #[test]
    fn two_runs_send_exactly_the_same_movement() {
        let (mut first_mock, mut first_pc) = mock_and_pc();
        let (mut second_mock, mut second_pc) = mock_and_pc();

        for millisecond in 0..200 {
            first_mock.step(at(millisecond * 1_000_000)).unwrap();
            second_mock.step(at(millisecond * 1_000_000)).unwrap();
        }
        let first_heads = heads_received_by(&mut first_pc);

        assert!(first_heads.len() > 10);
        assert_eq!(first_heads, heads_received_by(&mut second_pc));
        assert_eq!(first_heads[5], head_pose_at(5));
    }

    #[test]
    fn the_mock_knows_when_the_pc_answers() {
        let (mut mock, mut pc) = mock_and_pc();
        assert!(!mock.is_connected(at(0)));

        mock.step(at(0)).unwrap();
        heads_received_by(&mut pc);
        mock.step(at(1)).unwrap();

        assert!(mock.is_connected(at(1)));
    }

    #[test]
    fn there_is_no_picture_before_the_first_frame() {
        let (mut mock, _pc) = mock_and_pc();

        mock.step(at(0)).unwrap();

        assert!(mock.newest_picture().is_none());
        assert_eq!(mock.pictures_shown(), 0);
    }

    #[test]
    fn a_frame_from_the_pc_becomes_a_picture() {
        let (mut mock, mut pc) = mock_and_pc();
        let mut encoder = new_encoder();

        pc.send(&video_message(&mut encoder, 0), 0).unwrap();
        mock.step(at(0)).unwrap();

        assert_eq!(mock.pictures_shown(), 1);
        assert!(difference_from_shown(&mock, 0) < CLOSE_ENOUGH);
    }

    #[test]
    fn the_picture_follows_the_newest_frame() {
        let (mut mock, mut pc) = mock_and_pc();
        let mut encoder = new_encoder();

        for frame_number in 0..5 {
            pc.send(&video_message(&mut encoder, frame_number), 0)
                .unwrap();
            mock.step(at(0)).unwrap();
        }

        assert_eq!(mock.pictures_shown(), 5);
        assert!(difference_from_shown(&mock, 4) < CLOSE_ENOUGH);
    }

    #[test]
    fn a_frame_that_arrives_after_a_newer_one_is_ignored() {
        let (first, mut raw_pc) = FakeNetwork::new().links();
        let mut mock = Mock::new(Connection::new(Box::new(first))).unwrap();
        let mut encoder = new_encoder();
        let older = split_into_packets(&video_message(&mut encoder, 0), 1, 0).unwrap();
        let newer = split_into_packets(&video_message(&mut encoder, 1), 2, 0).unwrap();

        for packet in newer.iter().chain(&older) {
            yume_net::PacketLink::send(&mut raw_pc, packet).unwrap();
        }
        mock.step(at(0)).unwrap();

        assert_eq!(mock.pictures_shown() + mock.broken_frames(), 1);
    }

    #[test]
    fn the_picture_recovers_at_the_next_keyframe_after_a_lost_frame() {
        let (mut mock, mut pc) = mock_and_pc();
        let mut encoder = new_encoder();
        let frames_until_next_keyframe = FRAMES_BETWEEN_KEYFRAMES as usize;

        for frame_number in 0..=frames_until_next_keyframe {
            let message = video_message(&mut encoder, frame_number);
            if frame_number != 3 {
                pc.send(&message, 0).unwrap();
            }
            mock.step(at(0)).unwrap();
        }

        assert!(difference_from_shown(&mock, frames_until_next_keyframe) < CLOSE_ENOUGH);
    }

    #[test]
    fn the_picture_keeps_recovering_with_two_percent_packet_loss() {
        let network = FakeNetwork::new();
        let (mut mock, mut pc) = mock_and_pc_on(&network);
        let mut encoder = new_encoder();
        network.lose_one_packet_in(50);
        let mut good_pictures = 0;

        for frame_number in 0..300 {
            let now_nanos = frame_number as u64 * 33_000_000;
            pc.send(&video_message(&mut encoder, frame_number), now_nanos)
                .unwrap();
            let shown_before = mock.pictures_shown();
            mock.step(at(now_nanos)).unwrap();
            let got_a_picture = mock.pictures_shown() > shown_before;
            if got_a_picture && difference_from_shown(&mock, frame_number) < CLOSE_ENOUGH {
                good_pictures += 1;
            }
        }

        assert!(good_pictures > 180, "only {good_pictures} of 300 were good");
        assert!(mock.is_connected(at(299 * 33_000_000)));
    }

    #[test]
    fn both_hands_are_sent_and_the_right_one_squeezes_at_the_start() {
        let (mut mock, mut pc) = mock_and_pc();

        mock.step(at(0)).unwrap();

        let received = pc.poll(0).unwrap().unwrap();
        let Message::Pose(pose) = received.message else {
            panic!("expected a pose");
        };
        assert_eq!(pose.left_controller, Some(left_hand_pose_at(0)));
        assert_eq!(pose.right_controller, Some(right_hand_pose_at(0)));
        assert_eq!(pose.right_input.grip, 1.0);
        assert_eq!(pose.left_input, ControllerState::RELEASED);
    }

    #[test]
    fn vibrations_from_the_pc_are_counted() {
        let (mut mock, mut pc) = mock_and_pc();
        let vibration = Message::Vibration(yume_protocol::Vibration {
            controller: yume_protocol::Controller::Right,
            strength: 1.0,
            length_millis: 20,
        });

        pc.send(&vibration, 0).unwrap();
        pc.send(&vibration, 0).unwrap();
        mock.step(at(0)).unwrap();

        assert_eq!(mock.vibrations(), 2);
    }

    const TEN_MILLIS: u64 = 10_000_000;

    fn half_a_second_of_tone() -> Sound {
        let mut samples = Vec::new();
        for piece_number in 0..50 {
            samples.extend(yume_audio::tone_piece(
                yume_audio::Channels::Mono,
                300.0,
                piece_number,
            ));
        }
        Sound {
            channels: yume_audio::Channels::Mono,
            samples,
        }
    }

    fn mic_pieces_received_by(pc: &mut Connection) -> usize {
        let mut pieces = 0;
        while let Some(received) = pc.poll(0).unwrap() {
            if let Message::MicSound { .. } = received.message {
                pieces += 1;
            }
        }
        pieces
    }

    #[test]
    fn the_mic_sends_one_piece_every_ten_milliseconds() {
        let (mut mock, mut pc) = mock_and_pc();
        mock.speak(&half_a_second_of_tone());

        for tick in 0..=20 {
            mock.step(at(tick * TEN_MILLIS)).unwrap();
        }

        assert_eq!(mic_pieces_received_by(&mut pc), 20);
        assert_eq!(mock.mic_pieces_sent(), 20);
    }

    #[test]
    fn muting_stops_mic_packets() {
        let (mut mock, mut pc) = mock_and_pc();
        mock.speak(&half_a_second_of_tone());
        mock.step(at(0)).unwrap();
        mock.step(at(5 * TEN_MILLIS)).unwrap();
        let before = mic_pieces_received_by(&mut pc);

        mock.set_muted(true);
        mock.step(at(10 * TEN_MILLIS)).unwrap();
        let while_muted = mic_pieces_received_by(&mut pc);
        mock.set_muted(false);
        mock.step(at(15 * TEN_MILLIS)).unwrap();
        let after = mic_pieces_received_by(&mut pc);

        assert_eq!((before, while_muted, after), (5, 0, 5));
    }

    #[test]
    fn game_sound_from_the_pc_is_heard() {
        let (mut mock, mut pc) = mock_and_pc();
        let mut encoder = yume_audio::SoundEncoder::new(yume_audio::Channels::Stereo).unwrap();
        mock.step(at(0)).unwrap();

        for piece_number in 0..60 {
            let piece = yume_audio::tone_piece(yume_audio::Channels::Stereo, 440.0, piece_number);
            let opus = encoder.encode(&piece).unwrap();
            pc.send(&Message::GameSound { opus }, 0).unwrap();
            mock.step(at((piece_number + 1) * TEN_MILLIS)).unwrap();
        }

        assert!(mock.sound().loudness_heard() > 3_000.0);
        assert!((mock.sound().pitch_heard() - 440.0).abs() < 20.0);
    }
}
