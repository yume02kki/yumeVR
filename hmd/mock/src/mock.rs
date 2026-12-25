use crate::movement::{
    POSES_PER_SECOND, head_pose_at, left_hand_pose_at, right_grip_at, right_hand_pose_at,
};
use crate::sound::MockSound;
use yume_audio::{AudioError, Sound};
use yume_common::{ControllerState, HmdTime, Rotation};
use yume_net::{Connection, NetError, SILENCE_LIMIT_NANOS};
use yume_pairing::{HmdSide, Pin, StoredKey};
use yume_protocol::{
    Arrival, DeviceStatus, FrameNumbers, Message, PoseMessage, Received, VideoReport,
};
use yume_video::{Decoder, Picture, VideoError};

const NANOS_BETWEEN_POSES: u64 = 1_000_000_000 / POSES_PER_SECOND;
const VIDEO_REPORTS_PER_SECOND: u64 = 5;

#[derive(Debug)]
pub enum MockError {
    Video(VideoError),
    Audio(AudioError),
}

pub struct Mock {
    connection: Connection,
    pairing: Option<HmdSide>,
    session_started: Option<HmdTime>,
    newly_paired: bool,
    sound: MockSound,
    mic_pieces_sent: u64,
    decoder: Decoder,
    poses_sent: u64,
    first_pose_time: Option<HmdTime>,
    frame_numbers: FrameNumbers,
    newest_picture: Option<Picture>,
    frames_since_the_report: u16,
    frames_lost_since_the_report: u16,
    pictures_shown: u64,
    broken_frames: u64,
    vibrations: u64,
    keys: Keys,
    stands_still: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Keys {
    pub menu: bool,
    pub trigger: bool,
    pub stick_click: bool,
    pub grip: bool,
    pub primary: bool,
    pub secondary: bool,
    pub walk_sideways: f32,
    pub walk_forward: f32,
    pub turn: f32,
    pub aim_to_the_left: f32,
    pub aim_up: f32,
}

impl Mock {
    pub fn new(connection: Connection) -> Result<Mock, MockError> {
        Ok(Mock {
            connection,
            pairing: None,
            session_started: None,
            newly_paired: false,
            sound: MockSound::new().map_err(MockError::Audio)?,
            mic_pieces_sent: 0,
            decoder: Decoder::new().map_err(MockError::Video)?,
            poses_sent: 0,
            first_pose_time: None,
            frame_numbers: FrameNumbers::default(),
            newest_picture: None,
            frames_since_the_report: 0,
            frames_lost_since_the_report: 0,
            pictures_shown: 0,
            broken_frames: 0,
            vibrations: 0,
            keys: Keys::default(),
            stands_still: false,
        })
    }

    pub fn hold_keys(&mut self, keys: Keys) {
        self.keys = keys;
    }

    pub fn stand_still(&mut self, still: bool) {
        self.stands_still = still;
    }

    pub fn step(&mut self, now: HmdTime) -> Result<(), NetError> {
        if !self.is_connected(now) {
            self.frame_numbers = FrameNumbers::default();
        }
        self.receive_everything(now)?;
        self.keep_pairing_going(now)?;
        if self.waits_for_a_session() {
            return Ok(());
        }
        if self.is_time_for_a_pose(now) {
            self.send_next_pose(now)?;
        }
        for _ in 0..self.sound.pieces_due(now.as_nanos()) {
            self.sound.play_next_piece();
            self.send_mic_piece(now)?;
        }
        Ok(())
    }

    pub fn talk_only_sealed(&mut self, hmd_side: HmdSide) {
        self.pairing = Some(hmd_side);
        self.connection.accept_only_sealed(true);
    }

    pub fn pin_to_show(&self) -> Option<Pin> {
        self.pairing.as_ref()?.pin_to_show()
    }

    pub fn is_sealed(&self) -> bool {
        self.connection.is_sealed()
    }

    pub fn take_new_pairing(&mut self) -> Option<StoredKey> {
        if !std::mem::take(&mut self.newly_paired) {
            return None;
        }
        let hmd_side = self.pairing.as_ref()?;
        Some(StoredKey {
            hmd_id: hmd_side.id(),
            key: hmd_side.pair_key()?,
        })
    }

    fn waits_for_a_session(&self) -> bool {
        match &self.pairing {
            Some(hmd_side) => !hmd_side.is_in_session(),
            None => false,
        }
    }

    fn keep_pairing_going(&mut self, now: HmdTime) -> Result<(), NetError> {
        let session_is_lost = self.session_is_lost(now);
        let Some(hmd_side) = &mut self.pairing else {
            return Ok(());
        };
        if session_is_lost {
            hmd_side.the_session_was_lost();
            self.connection.end_session();
            self.session_started = None;
        }
        match hmd_side.step(now.as_nanos()) {
            Some(message) => self.connection.send(&message, now.as_nanos()),
            None => Ok(()),
        }
    }

    fn session_is_lost(&self, now: HmdTime) -> bool {
        let Some(session_started) = self.session_started else {
            return false;
        };
        let session_age = now.nanos_since(session_started);
        session_age > SILENCE_LIMIT_NANOS && !self.is_connected(now)
    }

    fn handle_pairing(&mut self, message: &Message, now: HmdTime) -> Result<(), NetError> {
        let Some(hmd_side) = &mut self.pairing else {
            return Ok(());
        };
        let answer = hmd_side.handle(message);
        if answer.newly_paired {
            self.newly_paired = true;
        }
        if let Some(session) = answer.session {
            self.connection.start_session(session);
            self.session_started = Some(now);
        }
        match answer.send {
            Some(message) => self.connection.send(&message, now.as_nanos()),
            None => Ok(()),
        }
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
                Ok(Some(received)) => {
                    if received.message.message_type().is_sent_before_a_session() {
                        self.handle_pairing(&received.message, now)?;
                    } else {
                        self.handle(received);
                    }
                }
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
        let Arrival::Next { frames_lost } = self.frame_numbers.take(frame.number) else {
            return;
        };
        let lost = u16::try_from(frames_lost).unwrap_or(u16::MAX);
        self.frames_lost_since_the_report = self.frames_lost_since_the_report.saturating_add(lost);
        self.frames_since_the_report = self.frames_since_the_report.saturating_add(1);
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
            eye_distance: Some(630),
            name: String::from("yume-mock"),
        };
        let message = Message::DeviceStatus(status);
        self.connection.send(&message, now.as_nanos())
    }

    /// Like a real HMD, it asks for a whole picture after a frame was lost on the way.
    fn send_video_report(&mut self, now: HmdTime) -> Result<(), NetError> {
        let frames_lost = std::mem::take(&mut self.frames_lost_since_the_report);
        let report = VideoReport {
            frames_received: std::mem::take(&mut self.frames_since_the_report),
            frames_lost,
            wants_a_whole_picture: frames_lost > 0,
        };
        let message = Message::VideoReport(report);
        self.connection.send(&message, now.as_nanos())
    }

    fn send_next_pose(&mut self, now: HmdTime) -> Result<(), NetError> {
        let moved = match self.stands_still {
            true => 0,
            false => self.poses_sent,
        };
        let mut left_input = ControllerState::RELEASED;
        left_input.menu_button = self.keys.menu;
        left_input.stick_x = self.keys.walk_sideways;
        left_input.stick_y = self.keys.walk_forward;
        let mut right_input = ControllerState::RELEASED;
        right_input.stick_click = self.keys.stick_click;
        right_input.stick_x = self.keys.turn;
        right_input.primary_button = self.keys.primary;
        right_input.secondary_button = self.keys.secondary;
        if !self.stands_still {
            right_input.grip = right_grip_at(self.poses_sent);
        }
        if self.keys.grip {
            right_input.grip = 1.0;
        }
        if self.keys.trigger {
            right_input.trigger = 1.0;
        }
        let aim_up = Rotation {
            x: (self.keys.aim_up / 2.0).sin(),
            y: 0.0,
            z: 0.0,
            w: (self.keys.aim_up / 2.0).cos(),
        };
        let aim = Rotation::to_the_left(self.keys.aim_to_the_left).after(aim_up);
        let mut right_hand = right_hand_pose_at(moved);
        right_hand.rotation = right_hand.rotation.after(aim);
        let pose = PoseMessage {
            left_input,
            right_input,
            head: Some(head_pose_at(moved)),
            left_controller: Some(left_hand_pose_at(moved)),
            right_controller: Some(right_hand),
        };
        self.connection.send(&Message::Pose(pose), now.as_nanos())?;
        if self.poses_sent.is_multiple_of(POSES_PER_SECOND) {
            self.send_device_status(now)?;
        }
        if self
            .poses_sent
            .is_multiple_of(POSES_PER_SECOND / VIDEO_REPORTS_PER_SECOND)
        {
            self.send_video_report(now)?;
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
    use yume_pairing::PcSide;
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
            number: frame_number as u32,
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

    fn pc_side_answers(
        pc: &mut Connection,
        pc_side: &mut PcSide,
        pin: Option<Pin>,
        now_nanos: u64,
    ) {
        while let Some(received) = pc.poll(now_nanos).unwrap() {
            let answer = pc_side.handle(&received.message, false);
            if let Some(session) = answer.session {
                pc.start_session(session);
            }
            if let Some(message) = answer.send {
                pc.send(&message, now_nanos).unwrap();
            }
        }
        if let Some(pin) = pin
            && let Some(message) = pc_side.type_pin(pin, now_nanos)
        {
            pc.send(&message, now_nanos).unwrap();
        }
    }

    fn sealed_mock_and_pc() -> (Mock, Connection, PcSide) {
        let (mut mock, mut pc) = mock_and_pc();
        mock.talk_only_sealed(HmdSide::new([8; 16], None));
        pc.accept_only_sealed(true);
        (mock, pc, PcSide::new(Vec::new()))
    }

    fn pair_and_start(mock: &mut Mock, pc: &mut Connection, pc_side: &mut PcSide) {
        let pin = mock.pin_to_show();
        for step in 0..6 {
            mock.step(at(step)).unwrap();
            pc_side_answers(pc, pc_side, pin, step);
        }
    }

    #[test]
    fn a_mock_that_talks_only_sealed_sends_no_poses_before_it_is_paired() {
        let (mut mock, mut pc, _pc_side) = sealed_mock_and_pc();

        for step in 0..10 {
            mock.step(at(step * 100_000_000)).unwrap();
        }

        assert_eq!(mock.poses_sent(), 0);
        assert!(mock.pin_to_show().is_some());
        while let Some(received) = pc.poll(0).unwrap() {
            assert!(received.message.message_type().is_sent_before_a_session());
        }
    }

    #[test]
    fn the_mock_pairs_starts_a_session_and_sends_sealed_poses() {
        let (mut mock, mut pc, mut pc_side) = sealed_mock_and_pc();

        pair_and_start(&mut mock, &mut pc, &mut pc_side);
        mock.step(at(50_000_000)).unwrap();

        assert!(mock.is_sealed());
        assert!(mock.pin_to_show().is_none());
        assert!(mock.take_new_pairing().is_some());
        assert!(mock.take_new_pairing().is_none());
        assert!(!heads_received_by(&mut pc).is_empty());
        assert!(mock.poses_sent() > 0);
    }

    #[test]
    fn the_mock_starts_a_new_session_when_the_pc_goes_silent() {
        let (mut mock, mut pc, mut pc_side) = sealed_mock_and_pc();
        pair_and_start(&mut mock, &mut pc, &mut pc_side);
        let much_later = 10_000_000_000;

        mock.step(at(much_later)).unwrap();

        assert!(!mock.is_sealed());
        let mut asked_for_a_session = false;
        pc.end_session();
        while let Some(received) = pc.poll(much_later).unwrap() {
            asked_for_a_session |= matches!(received.message, Message::SessionStart(_));
        }
        assert!(asked_for_a_session);
    }

    #[test]
    fn held_keys_are_sent_as_buttons_and_turn_the_right_hand() {
        let (mut mock, mut pc) = mock_and_pc();
        mock.stand_still(true);
        mock.hold_keys(Keys {
            menu: true,
            trigger: true,
            stick_click: true,
            grip: true,
            primary: true,
            secondary: true,
            walk_sideways: -1.0,
            walk_forward: 1.0,
            turn: 1.0,
            aim_to_the_left: 0.5,
            aim_up: 0.0,
        });

        mock.step(at(0)).unwrap();

        let received = pc.poll(0).unwrap().unwrap();
        let Message::Pose(pose) = received.message else {
            panic!("expected a pose");
        };
        assert!(pose.left_input.menu_button);
        assert_eq!(pose.right_input.trigger, 1.0);
        assert!(pose.right_input.stick_click);
        assert_eq!(pose.right_input.grip, 1.0);
        assert!(pose.right_input.primary_button && pose.right_input.secondary_button);
        assert_eq!(
            (pose.left_input.stick_x, pose.left_input.stick_y),
            (-1.0, 1.0)
        );
        assert_eq!(pose.right_input.stick_x, 1.0);
        let turned = pose.right_controller.unwrap().rotation.turn_to_the_left();
        assert!((turned - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_mock_that_stands_still_squeezes_nothing_by_itself() {
        let (mut mock, mut pc) = mock_and_pc();
        mock.stand_still(true);

        mock.step(at(0)).unwrap();

        let received = pc.poll(0).unwrap().unwrap();
        let Message::Pose(pose) = received.message else {
            panic!("expected a pose");
        };
        assert_eq!(pose.right_input.grip, 0.0);
    }

    #[test]
    fn a_mock_that_stands_still_keeps_sending_the_first_head_pose() {
        let (mut mock, mut pc) = mock_and_pc();
        mock.stand_still(true);

        mock.step(at(0)).unwrap();
        mock.step(at(1_000_000_000)).unwrap();

        let heads = heads_received_by(&mut pc);
        assert!(heads.len() > 1);
        assert!(heads.iter().all(|head| *head == heads[0]));
    }
}
