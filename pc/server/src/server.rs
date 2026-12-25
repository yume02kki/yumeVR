use crate::games::{Games, Merged};
use crate::sound::SoundStreams;
use crate::sound_devices::SoundDevices;
use crate::status::Status;
use crate::video_stream::{VideoStream, nanos_between};
use std::time::Instant;
use yume_audio::AudioError;
use yume_common::{PcTime, Pose};
use yume_compositor::Compositor;
use yume_ipc::{Buzz, GameEvent, Hand, Side, Tracking};
use yume_net::{Connection, NetError, SILENCE_LIMIT_NANOS};
use yume_pairing::{PcSide, Pin, StoredKey};
use yume_protocol::{
    Controller, DeviceStatus, Message, PoseMessage, Received, Vibration, VideoFrame,
};
use yume_trackers::Trackers;
use yume_video::{CardEncoder, VideoError};

#[derive(Debug)]
pub enum ServerError {
    Net(NetError),
    Video(VideoError),
    Audio(AudioError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingStatus {
    pub required: bool,
    pub waiting_for_a_pin: bool,
    pub wrong_tries: u32,
    pub paired_hmds: usize,
    pub sealed: bool,
}

pub struct Server {
    connection: Connection,
    pairing: PcSide,
    pairing_required: bool,
    paired_hmds_changed: bool,
    session_started: Option<PcTime>,
    trackers: Trackers,
    video: VideoStream,
    games: Games,
    sound: SoundStreams,
    sound_devices: Option<SoundDevices>,
    pc_sound_goes_to_the_hmd: bool,
    hmd_was_connected: bool,
    newest_pose: Option<PoseMessage>,
    newest_pose_counter: Option<u32>,
    device_status: Option<DeviceStatus>,
    device_status_counter: Option<u32>,
    bad_packets: u64,
}

impl Server {
    pub fn new(connection: Connection) -> Result<Server, ServerError> {
        Ok(Server {
            connection,
            pairing: PcSide::new(Vec::new()),
            pairing_required: false,
            paired_hmds_changed: false,
            session_started: None,
            trackers: Trackers::none(),
            video: VideoStream::new().map_err(ServerError::Video)?,
            games: Games::new(None),
            sound: SoundStreams::new().map_err(ServerError::Audio)?,
            sound_devices: None,
            pc_sound_goes_to_the_hmd: false,
            hmd_was_connected: false,
            newest_pose: None,
            newest_pose_counter: None,
            device_status: None,
            device_status_counter: None,
            bad_packets: 0,
        })
    }

    pub fn use_paired_hmds(&mut self, paired: Vec<StoredKey>) {
        self.pairing = PcSide::new(paired);
    }

    pub fn require_pairing(&mut self, required: bool) {
        self.pairing_required = required;
        self.connection.accept_only_sealed(required);
    }

    pub fn type_pin(&mut self, pin: Pin, now: PcTime) -> Result<(), ServerError> {
        let Some(answer) = self.pairing.type_pin(pin, now.as_nanos()) else {
            return Ok(());
        };
        let sent = self.connection.send(&answer, now.as_nanos());
        sent.map_err(ServerError::Net)
    }

    pub fn forget_every_hmd(&mut self) {
        self.pairing.forget_every_hmd();
        self.connection.end_session();
        self.session_started = None;
        self.paired_hmds_changed = true;
    }

    pub fn paired_hmds(&self) -> &[StoredKey] {
        self.pairing.paired()
    }

    pub fn take_paired_hmds_changed(&mut self) -> bool {
        std::mem::take(&mut self.paired_hmds_changed)
    }

    pub fn pairing_status(&self) -> PairingStatus {
        PairingStatus {
            required: self.pairing_required,
            waiting_for_a_pin: self.pairing.is_waiting_for_a_pin(),
            wrong_tries: self.pairing.wrong_tries(),
            paired_hmds: self.pairing.paired().len(),
            sealed: self.connection.is_sealed(),
        }
    }

    pub fn use_trackers(&mut self, trackers: Trackers) {
        self.trackers = trackers;
    }

    pub fn use_sound_devices(&mut self, sound_devices: SoundDevices) {
        self.sound_devices = Some(sound_devices);
    }

    pub fn show_games_with(&mut self, compositor: Compositor) {
        self.games = Games::new(Some(compositor));
    }

    pub fn show_games_on_the_card(&mut self, compositor: Compositor, card_encoder: CardEncoder) {
        self.games = Games::for_the_encoder(compositor);
        self.video.use_card_encoder(card_encoder);
    }

    pub fn handle_game_events(
        &mut self,
        events: Vec<GameEvent>,
        now: PcTime,
    ) -> Result<(), ServerError> {
        for event in events {
            match event {
                GameEvent::Vibration { buzz, .. } => self.send_vibration(buzz, now)?,
                other => self.games.handle(other),
            }
        }
        Ok(())
    }

    pub fn tracking(&self, now: PcTime) -> Tracking {
        let Some(pose) = self.newest_pose else {
            return Tracking::NOTHING;
        };
        if !self.connection.is_connected(now.as_nanos()) {
            return Tracking::NOTHING;
        }
        Tracking {
            head: pose.head,
            left: Hand {
                pose: pose.left_controller,
                input: pose.left_input,
            },
            right: Hand {
                pose: pose.right_controller,
                input: pose.right_input,
            },
            trackers: self.trackers.poses(pose.head),
        }
    }

    fn send_vibration(&mut self, buzz: Buzz, now: PcTime) -> Result<(), ServerError> {
        if !self.connection.is_connected(now.as_nanos()) {
            return Ok(());
        }
        let controller = match buzz.side {
            Side::Left => Controller::Left,
            Side::Right => Controller::Right,
        };
        let message = Message::Vibration(Vibration {
            controller,
            strength: buzz.strength,
            length_millis: buzz.length_millis,
        });
        let sent = self.connection.send(&message, now.as_nanos());
        sent.map_err(ServerError::Net)
    }

    pub fn device_status(&self) -> Option<&DeviceStatus> {
        self.device_status.as_ref()
    }

    pub fn is_showing_a_game(&self) -> bool {
        self.games.is_showing_a_game()
    }

    pub fn step(&mut self, now: PcTime) -> Result<(), ServerError> {
        if !self.connection.is_connected(now.as_nanos()) {
            self.newest_pose = None;
            self.newest_pose_counter = None;
            self.device_status = None;
            self.device_status_counter = None;
        }
        self.receive_everything(now).map_err(ServerError::Net)?;
        self.keep_pairing_going(now).map_err(ServerError::Net)?;
        self.move_sound(now).map_err(ServerError::Net)?;
        self.send_video_if_due(now)
    }

    fn move_sound(&mut self, now: PcTime) -> Result<(), NetError> {
        let connected = self.connection.is_connected(now.as_nanos());
        self.point_pc_sound_at_the_hmd(connected);
        let mut recorded = Vec::new();
        if let Some(sound_devices) = &mut self.sound_devices {
            recorded = sound_devices.recorded_pieces();
        }
        for piece in recorded {
            self.send_game_sound(&piece, now)?;
        }
        for piece in self.sound.mic_pieces_due(now.as_nanos()) {
            if let Some(sound_devices) = &mut self.sound_devices {
                sound_devices.play_into_the_mic(&piece);
            }
        }
        Ok(())
    }

    fn point_pc_sound_at_the_hmd(&mut self, connected: bool) {
        if connected == self.pc_sound_goes_to_the_hmd {
            return;
        }
        self.pc_sound_goes_to_the_hmd = connected;
        if !connected {
            self.sound.forget_the_hmd();
        }
        let Some(sound_devices) = &mut self.sound_devices else {
            return;
        };
        match connected {
            true => sound_devices.send_pc_sound_to_the_hmd(),
            false => sound_devices.give_back_the_speakers(),
        }
    }

    fn send_game_sound(&mut self, piece: &[i16], now: PcTime) -> Result<(), NetError> {
        if !self.connection.is_connected(now.as_nanos()) {
            return Ok(());
        }
        let Some(opus) = self.sound.compress_game_sound(piece) else {
            return Ok(());
        };
        let message = Message::GameSound { opus };
        self.connection.send(&message, now.as_nanos())
    }

    pub fn status(&self, now: PcTime) -> Status {
        let hmd_connected = self.connection.is_connected(now.as_nanos());
        let mut head = None;
        if hmd_connected {
            head = self.newest_head();
        }
        Status {
            hmd_connected,
            clock_check: self.connection.clock_check(),
            head,
            bad_packets: self.bad_packets,
            video: self.video.status(),
            sound: self.sound.status(),
        }
    }

    fn receive_everything(&mut self, now: PcTime) -> Result<(), NetError> {
        loop {
            match self.connection.poll(now.as_nanos()) {
                Ok(Some(received)) => self.handle(received, now)?,
                Ok(None) => return Ok(()),
                Err(NetError::BadPacket(_)) => self.bad_packets += 1,
                Err(error) => return Err(error),
            }
        }
    }

    fn handle(&mut self, received: Received, now: PcTime) -> Result<(), NetError> {
        if received.message.message_type().is_sent_before_a_session() {
            return self.handle_pairing(&received.message, now);
        }
        self.handle_in_a_session(received);
        Ok(())
    }

    fn handle_pairing(&mut self, message: &Message, now: PcTime) -> Result<(), NetError> {
        let session_is_alive = self.session_is_alive(now);
        let answer = self.pairing.handle(message, session_is_alive);
        if answer.newly_paired {
            self.paired_hmds_changed = true;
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

    fn session_is_alive(&self, now: PcTime) -> bool {
        self.connection.is_sealed() && self.connection.is_connected(now.as_nanos())
    }

    fn keep_pairing_going(&mut self, now: PcTime) -> Result<(), NetError> {
        if let Some(answer_again) = self.pairing.step(now.as_nanos()) {
            self.connection.send(&answer_again, now.as_nanos())?;
        }
        let Some(session_started) = self.session_started else {
            return Ok(());
        };
        let session_age = now.as_nanos().saturating_sub(session_started.as_nanos());
        if session_age > SILENCE_LIMIT_NANOS && !self.connection.is_connected(now.as_nanos()) {
            self.connection.end_session();
            self.pairing.the_session_ended();
            self.session_started = None;
        }
        Ok(())
    }

    fn handle_in_a_session(&mut self, received: Received) {
        if let Message::MicSound { opus } = received.message {
            self.sound.add_mic_sound(opus, received.counter);
            return;
        }
        if let Message::DeviceStatus(device_status) = received.message {
            self.keep_device_status(device_status, received.counter);
            return;
        }
        let Message::Pose(pose) = received.message else {
            return;
        };
        if let Some(newest_counter) = self.newest_pose_counter
            && received.counter <= newest_counter
        {
            return;
        }
        self.newest_pose = Some(pose);
        self.newest_pose_counter = Some(received.counter);
    }

    fn keep_device_status(&mut self, device_status: DeviceStatus, counter: u32) {
        if let Some(newest_counter) = self.device_status_counter
            && counter <= newest_counter
        {
            return;
        }
        self.device_status = Some(device_status);
        self.device_status_counter = Some(counter);
    }

    fn send_video_if_due(&mut self, now: PcTime) -> Result<(), ServerError> {
        let hmd_connected = self.connection.is_connected(now.as_nanos());
        if hmd_connected && !self.hmd_was_connected {
            self.video.request_keyframe();
        }
        self.hmd_was_connected = hmd_connected;
        if !hmd_connected || !self.video.is_time_for_a_frame(now) {
            return Ok(());
        }
        let head = self.newest_head().unwrap_or(Pose::IDENTITY);
        let frame = self.next_frame(head, now).map_err(ServerError::Video)?;
        let send_started = Instant::now();
        let message = Message::VideoFrame(frame);
        let sent = self.connection.send(&message, now.as_nanos());
        sent.map_err(ServerError::Net)?;
        self.video
            .note_frame_sent(nanos_between(send_started, Instant::now()));
        Ok(())
    }

    fn next_frame(&mut self, head: Pose, now: PcTime) -> Result<VideoFrame, VideoError> {
        let draw_started = Instant::now();
        let Some(from_game) = self.games.picture() else {
            return self.video.next_frame(head, now);
        };
        let draw_nanos = nanos_between(draw_started, Instant::now());
        let game_head = from_game.head.unwrap_or(head);
        let picture = match from_game.merged {
            Merged::Bytes(picture) => picture,
            Merged::OnTheCard => {
                let encoded = self.video.encode_card_frame(game_head, draw_nanos, now);
                return match encoded {
                    Ok(frame) => Ok(frame),
                    Err(error) => self.give_up_on_the_card(error, head, now),
                };
            }
        };
        self.video
            .encode_frame(&picture, game_head, draw_nanos, now)
    }

    fn give_up_on_the_card(
        &mut self,
        error: VideoError,
        head: Pose,
        now: PcTime,
    ) -> Result<VideoFrame, VideoError> {
        println!("the graphics card stopped encoding, so games are no longer shown: {error:?}");
        self.games.stop_showing_games();
        self.video.stop_using_the_card_encoder();
        self.video.next_frame(head, now)
    }

    fn newest_head(&self) -> Option<Pose> {
        match self.newest_pose {
            Some(pose) => pose.head,
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::{ControllerState, TrackerRole};
    use yume_net::{FakeLink, FakeNetwork, PacketLink};
    use yume_pairing::HmdSide;
    use yume_protocol::{SessionAnswer, split_into_packets};
    use yume_video::Decoder;

    const SECOND: u64 = 1_000_000_000;

    fn at(nanos: u64) -> PcTime {
        PcTime::from_nanos(nanos)
    }

    fn server_and_raw_hmd_link() -> (Server, FakeLink) {
        let (first, second) = FakeNetwork::new().links();
        let server = Server::new(Connection::new(Box::new(first))).unwrap();
        (server, second)
    }

    fn server_and_hmd() -> (Server, Connection) {
        let (first, second) = FakeNetwork::new().links();
        let server = Server::new(Connection::new(Box::new(first))).unwrap();
        (server, Connection::new(Box::new(second)))
    }

    fn pose_with_head_at_x(x: f32) -> Message {
        let mut head = Pose::IDENTITY;
        head.position.x = x;
        Message::Pose(PoseMessage {
            left_input: ControllerState::RELEASED,
            right_input: ControllerState::RELEASED,
            head: Some(head),
            left_controller: None,
            right_controller: None,
        })
    }

    fn send(link: &mut FakeLink, message: &Message, counter: u32) {
        for packet in split_into_packets(message, counter, 0).unwrap() {
            link.send(&packet).unwrap();
        }
    }

    fn head_x(server: &Server, now: PcTime) -> Option<f32> {
        server.status(now).head.map(|head| head.position.x)
    }

    fn frames_received_by(hmd: &mut Connection, now_nanos: u64) -> Vec<VideoFrame> {
        let mut frames = Vec::new();
        while let Some(received) = hmd.poll(now_nanos).unwrap() {
            if let Message::VideoFrame(frame) = received.message {
                frames.push(frame);
            }
        }
        frames
    }

    #[test]
    fn before_any_packet_there_is_no_hmd() {
        let (mut server, _hmd) = server_and_raw_hmd_link();
        server.step(at(0)).unwrap();

        let status = server.status(at(0));

        assert!(!status.hmd_connected);
        assert_eq!(status.head, None);
    }

    #[test]
    fn a_pose_from_the_hmd_shows_up_in_the_status() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();

        send(&mut hmd, &pose_with_head_at_x(0.5), 1);
        server.step(at(0)).unwrap();

        assert!(server.status(at(0)).hmd_connected);
        assert_eq!(head_x(&server, at(0)), Some(0.5));
    }

    #[test]
    fn the_newest_pose_wins() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();

        send(&mut hmd, &pose_with_head_at_x(0.1), 1);
        send(&mut hmd, &pose_with_head_at_x(0.2), 2);
        server.step(at(0)).unwrap();

        assert_eq!(head_x(&server, at(0)), Some(0.2));
    }

    #[test]
    fn a_pose_that_arrives_late_is_ignored() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();

        send(&mut hmd, &pose_with_head_at_x(0.2), 2);
        send(&mut hmd, &pose_with_head_at_x(0.1), 1);
        server.step(at(0)).unwrap();

        assert_eq!(head_x(&server, at(0)), Some(0.2));
    }

    #[test]
    fn after_three_silent_seconds_the_hmd_is_gone() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();
        send(&mut hmd, &pose_with_head_at_x(0.5), 1);
        server.step(at(0)).unwrap();

        server.step(at(3 * SECOND)).unwrap();

        let status = server.status(at(3 * SECOND));
        assert!(!status.hmd_connected);
        assert_eq!(status.head, None);
    }

    #[test]
    fn an_hmd_that_comes_back_counting_from_one_is_accepted() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();
        send(&mut hmd, &pose_with_head_at_x(0.5), 900);
        server.step(at(0)).unwrap();
        server.step(at(4 * SECOND)).unwrap();

        send(&mut hmd, &pose_with_head_at_x(0.7), 1);
        server.step(at(5 * SECOND)).unwrap();

        assert!(server.status(at(5 * SECOND)).hmd_connected);
        assert_eq!(head_x(&server, at(5 * SECOND)), Some(0.7));
    }

    #[test]
    fn a_bad_packet_is_counted_and_the_next_pose_still_arrives() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();

        hmd.send(&[1, 2, 3]).unwrap();
        send(&mut hmd, &pose_with_head_at_x(0.5), 1);
        server.step(at(0)).unwrap();

        assert_eq!(server.status(at(0)).bad_packets, 1);
        assert_eq!(head_x(&server, at(0)), Some(0.5));
    }

    #[test]
    fn no_video_is_made_while_there_is_no_hmd() {
        let (mut server, mut hmd) = server_and_hmd();

        server.step(at(0)).unwrap();
        server.step(at(SECOND)).unwrap();

        assert_eq!(server.status(at(SECOND)).video.frames_sent, 0);
        assert!(frames_received_by(&mut hmd, SECOND).is_empty());
    }

    #[test]
    fn a_connected_hmd_gets_a_frame_drawn_for_its_newest_head_pose() {
        let (mut server, mut hmd) = server_and_hmd();
        hmd.send(&pose_with_head_at_x(0.25), 0).unwrap();

        server.step(at(0)).unwrap();
        let frames = frames_received_by(&mut hmd, 0);

        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].head_pose.position.x, 0.25);
        assert_eq!(server.status(at(0)).video.frames_sent, 1);
    }

    #[test]
    fn frames_go_out_ninety_times_a_second() {
        let (mut server, mut hmd) = server_and_hmd();
        let mut frames = 0;

        for millisecond in 0..1000 {
            let now_nanos = millisecond * 1_000_000;
            hmd.send(&pose_with_head_at_x(0.0), now_nanos).unwrap();
            server.step(at(now_nanos)).unwrap();
            frames += frames_received_by(&mut hmd, now_nanos).len();
        }

        assert_eq!(frames, 90);
    }

    #[test]
    fn an_hmd_that_comes_back_starts_with_a_complete_picture() {
        let (mut server, mut hmd) = server_and_hmd();
        hmd.send(&pose_with_head_at_x(0.0), 0).unwrap();
        server.step(at(0)).unwrap();
        hmd.send(&pose_with_head_at_x(0.0), 20_000_000).unwrap();
        server.step(at(20_000_000)).unwrap();
        frames_received_by(&mut hmd, 20_000_000);
        server.step(at(20_000_001)).unwrap();
        server.step(at(4 * SECOND)).unwrap();
        assert!(!server.status(at(4 * SECOND)).hmd_connected);

        hmd.send(&pose_with_head_at_x(0.0), 5 * SECOND).unwrap();
        server.step(at(5 * SECOND)).unwrap();
        let frames = frames_received_by(&mut hmd, 5 * SECOND);

        assert_eq!(frames.len(), 1);
        let decoded = Decoder::new().unwrap().decode(&frames[0].h264).unwrap();
        assert!(decoded.is_some());
    }

    fn pose_with_a_squeezing_right_hand() -> Message {
        let mut squeezing = ControllerState::RELEASED;
        squeezing.grip = 1.0;
        let mut hand = Pose::IDENTITY;
        hand.position.x = 0.25;
        Message::Pose(PoseMessage {
            left_input: ControllerState::RELEASED,
            right_input: squeezing,
            head: Some(Pose::IDENTITY),
            left_controller: None,
            right_controller: Some(hand),
        })
    }

    #[test]
    fn games_are_told_where_the_hands_are_and_what_is_pressed() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();
        send(&mut hmd, &pose_with_a_squeezing_right_hand(), 1);
        server.step(at(0)).unwrap();

        let tracking = server.tracking(at(0));

        assert_eq!(tracking.head, Some(Pose::IDENTITY));
        assert_eq!(tracking.left, Hand::MISSING);
        assert_eq!(tracking.right.input.grip, 1.0);
        assert_eq!(tracking.right.pose.unwrap().position.x, 0.25);
    }

    #[test]
    fn games_are_told_nothing_is_tracked_once_the_hmd_is_gone() {
        let (mut server, mut hmd) = server_and_raw_hmd_link();
        send(&mut hmd, &pose_with_a_squeezing_right_hand(), 1);
        server.step(at(0)).unwrap();

        assert_eq!(server.tracking(at(4 * SECOND)), Tracking::NOTHING);
    }

    #[test]
    fn a_vibration_from_a_game_is_sent_to_the_hmd() {
        let (mut server, mut hmd) = server_and_hmd();
        hmd.send(&pose_with_head_at_x(0.0), 0).unwrap();
        server.step(at(0)).unwrap();
        let buzz = Buzz {
            side: Side::Right,
            strength: 0.5,
            length_millis: 40,
        };
        let events = vec![GameEvent::Vibration { game: 1, buzz }];

        server.handle_game_events(events, at(0)).unwrap();

        let mut vibrations = Vec::new();
        while let Some(received) = hmd.poll(0).unwrap() {
            if let Message::Vibration(vibration) = received.message {
                vibrations.push(vibration);
            }
        }
        assert_eq!(
            vibrations,
            [Vibration {
                controller: Controller::Right,
                strength: 0.5,
                length_millis: 40
            }]
        );
    }

    const TEN_MILLIS: u64 = 10_000_000;

    fn game_sound_received_by(hmd: &mut Connection) -> usize {
        let mut pieces = 0;
        while let Some(received) = hmd.poll(0).unwrap() {
            if let Message::GameSound { .. } = received.message {
                pieces += 1;
            }
        }
        pieces
    }

    #[test]
    fn game_sound_goes_to_a_connected_hmd() {
        let (mut server, mut hmd) = server_and_hmd();
        let piece = yume_audio::tone_piece(yume_audio::Channels::Stereo, 440.0, 0);
        hmd.send(&pose_with_head_at_x(0.0), 0).unwrap();
        server.step(at(0)).unwrap();

        server.send_game_sound(&piece, at(0)).unwrap();
        server.send_game_sound(&piece, at(0)).unwrap();

        assert_eq!(game_sound_received_by(&mut hmd), 2);
        assert_eq!(server.status(at(0)).sound.game_pieces_sent, 2);
    }

    #[test]
    fn game_sound_is_not_sent_while_there_is_no_hmd() {
        let (mut server, mut hmd) = server_and_hmd();
        let piece = yume_audio::tone_piece(yume_audio::Channels::Stereo, 440.0, 0);

        server.send_game_sound(&piece, at(0)).unwrap();

        assert_eq!(game_sound_received_by(&mut hmd), 0);
    }

    #[test]
    fn mic_sound_from_the_hmd_is_counted_and_played() {
        let (mut server, mut hmd) = server_and_hmd();
        let mut encoder = yume_audio::SoundEncoder::new(yume_audio::Channels::Mono).unwrap();
        server.step(at(0)).unwrap();

        for piece_number in 0..20 {
            let piece = yume_audio::tone_piece(yume_audio::Channels::Mono, 300.0, piece_number);
            let opus = encoder.encode(&piece).unwrap();
            hmd.send(&Message::MicSound { opus }, 0).unwrap();
            server.step(at((piece_number + 1) * TEN_MILLIS)).unwrap();
        }

        let sound = server.status(at(20 * TEN_MILLIS)).sound;
        assert_eq!(sound.mic_pieces_received, 20);
        assert_eq!(sound.mic_gaps_covered, 0);
    }

    fn status_named(name: &str) -> Message {
        Message::DeviceStatus(DeviceStatus {
            head_battery: Some(82),
            left_battery: Some(64),
            right_battery: None,
            name: String::from(name),
        })
    }

    #[test]
    fn the_hmd_says_its_name_and_batteries() {
        let (mut server, mut hmd) = server_and_hmd();

        hmd.send(&status_named("Quest 3"), 0).unwrap();
        server.step(at(0)).unwrap();

        let status = server.device_status().unwrap();
        assert_eq!(status.name, "Quest 3");
        assert_eq!(status.head_battery, Some(82));
        assert_eq!(status.right_battery, None);
    }

    #[test]
    fn a_device_status_that_arrives_late_is_ignored() {
        let (mut server, mut link) = server_and_raw_hmd_link();

        send(&mut link, &status_named("new"), 9);
        send(&mut link, &status_named("old"), 8);
        server.step(at(0)).unwrap();

        assert_eq!(server.device_status().unwrap().name, "new");
    }

    #[test]
    fn the_device_status_is_forgotten_when_the_hmd_is_gone() {
        let (mut server, mut hmd) = server_and_hmd();
        hmd.send(&status_named("Quest 3"), 0).unwrap();
        server.step(at(0)).unwrap();

        server.step(at(3_000_000_000)).unwrap();

        assert!(server.device_status().is_none());
    }

    fn pair(server: &mut Server, hmd: &mut Connection, hmd_side: &mut HmdSide) {
        let pin = hmd_side.pin_to_show().unwrap();
        hmd.send(&hmd_side.step(0).unwrap(), 0).unwrap();
        server.step(at(0)).unwrap();
        assert!(server.pairing_status().waiting_for_a_pin);
        server.type_pin(pin, at(0)).unwrap();
        let answer = hmd.poll(0).unwrap().unwrap();
        let result = hmd_side.handle(&answer.message).send.unwrap();
        hmd.send(&result, 0).unwrap();
        server.step(at(0)).unwrap();
    }

    fn start_session(
        server: &mut Server,
        hmd: &mut Connection,
        hmd_side: &mut HmdSide,
        now_nanos: u64,
    ) {
        hmd.send(&hmd_side.step(now_nanos).unwrap(), now_nanos)
            .unwrap();
        server.step(at(now_nanos)).unwrap();
        let answer = pairing_message_received_by(hmd, now_nanos);
        let session = hmd_side.handle(&answer).session.unwrap();
        hmd.start_session(session);
    }

    fn pairing_message_received_by(hmd: &mut Connection, now_nanos: u64) -> Message {
        loop {
            let received = hmd.poll(now_nanos).unwrap().unwrap();
            if received.message.message_type().is_sent_before_a_session() {
                return received.message;
            }
        }
    }

    fn strict_server_and_hmd() -> (Server, Connection, HmdSide) {
        let (mut server, mut hmd) = server_and_hmd();
        server.require_pairing(true);
        hmd.accept_only_sealed(true);
        (server, hmd, HmdSide::new([5; 16], None))
    }

    #[test]
    fn an_hmd_that_is_not_paired_gets_nothing() {
        let (mut server, mut hmd) = server_and_hmd();
        server.require_pairing(true);

        for step in 0..20 {
            let now_nanos = step * 100_000_000;
            hmd.send(&pose_with_head_at_x(1.0), now_nanos).unwrap();
            server.step(at(now_nanos)).unwrap();
        }

        assert!(!server.status(at(2_000_000_000)).hmd_connected);
        assert!(hmd.poll(2_000_000_000).unwrap().is_none());
        assert!(!hmd.is_connected(2_000_000_000));
    }

    #[test]
    fn the_typed_pin_pairs_the_hmd() {
        let (mut server, mut hmd, mut hmd_side) = strict_server_and_hmd();

        pair(&mut server, &mut hmd, &mut hmd_side);

        assert_eq!(server.pairing_status().paired_hmds, 1);
        assert!(!server.pairing_status().waiting_for_a_pin);
        assert!(server.take_paired_hmds_changed());
        assert!(!server.take_paired_hmds_changed());
        assert!(server.paired_hmds()[0].key == hmd_side.pair_key().unwrap());
    }

    #[test]
    fn a_paired_hmd_sends_poses_and_gets_video_sealed() {
        let (mut server, mut hmd, mut hmd_side) = strict_server_and_hmd();
        pair(&mut server, &mut hmd, &mut hmd_side);
        start_session(&mut server, &mut hmd, &mut hmd_side, 0);

        hmd.send(&pose_with_head_at_x(2.5), 0).unwrap();
        server.step(at(0)).unwrap();
        server.step(at(20_000_000)).unwrap();

        assert!(server.pairing_status().sealed);
        assert_eq!(head_x(&server, at(20_000_000)), Some(2.5));
        assert!(!frames_received_by(&mut hmd, 20_000_000).is_empty());
    }

    #[test]
    fn a_wrong_pin_is_counted_and_does_not_pair() {
        let (mut server, mut hmd, mut hmd_side) = strict_server_and_hmd();
        let wrong = match hmd_side.pin_to_show().unwrap().as_text().as_str() {
            "0000" => Pin::from_text("1111").unwrap(),
            _ => Pin::from_text("0000").unwrap(),
        };
        hmd.send(&hmd_side.step(0).unwrap(), 0).unwrap();
        server.step(at(0)).unwrap();

        server.type_pin(wrong, at(0)).unwrap();
        let answer = hmd.poll(0).unwrap().unwrap();
        let result = hmd_side.handle(&answer.message).send.unwrap();
        hmd.send(&result, 0).unwrap();
        server.step(at(0)).unwrap();

        assert_eq!(server.pairing_status().wrong_tries, 1);
        assert_eq!(server.pairing_status().paired_hmds, 0);
    }

    #[test]
    fn a_paired_hmd_comes_back_without_a_pin() {
        let (mut server, mut hmd, mut hmd_side) = strict_server_and_hmd();
        pair(&mut server, &mut hmd, &mut hmd_side);
        start_session(&mut server, &mut hmd, &mut hmd_side, 0);
        let later = 10_000_000_000;
        server.step(at(later)).unwrap();
        assert!(!server.pairing_status().sealed);

        let mut hmd_side = HmdSide::new([5; 16], hmd_side.pair_key());
        hmd.end_session();
        start_session(&mut server, &mut hmd, &mut hmd_side, later);
        hmd.send(&pose_with_head_at_x(4.0), later).unwrap();
        server.step(at(later)).unwrap();

        assert_eq!(head_x(&server, at(later)), Some(4.0));
        assert!(!server.pairing_status().waiting_for_a_pin);
    }

    #[test]
    fn a_forgotten_hmd_has_to_pair_again() {
        let (mut server, mut hmd, mut hmd_side) = strict_server_and_hmd();
        pair(&mut server, &mut hmd, &mut hmd_side);

        server.forget_every_hmd();
        hmd.send(&hmd_side.step(0).unwrap(), 0).unwrap();
        server.step(at(0)).unwrap();
        let answer = hmd.poll(0).unwrap().unwrap();

        assert_eq!(server.pairing_status().paired_hmds, 0);
        assert_eq!(
            answer.message,
            Message::SessionAnswer(SessionAnswer::NotPaired)
        );
    }

    #[test]
    fn without_the_rule_an_hmd_that_never_paired_still_connects() {
        let (mut server, mut hmd) = server_and_hmd();

        hmd.send(&pose_with_head_at_x(1.5), 0).unwrap();
        server.step(at(0)).unwrap();

        assert_eq!(head_x(&server, at(0)), Some(1.5));
        assert!(!server.pairing_status().sealed);
    }

    #[test]
    fn a_plain_hmd_can_connect_after_a_sealed_one_has_left() {
        let (mut server, mut hmd) = server_and_hmd();
        let mut hmd_side = HmdSide::new([5; 16], None);
        pair(&mut server, &mut hmd, &mut hmd_side);
        start_session(&mut server, &mut hmd, &mut hmd_side, 0);
        hmd.end_session();
        let later = 10_000_000_000;

        server.step(at(later)).unwrap();
        hmd.send(&pose_with_head_at_x(3.0), later).unwrap();
        server.step(at(later)).unwrap();

        assert_eq!(head_x(&server, at(later)), Some(3.0));
    }

    #[test]
    fn games_are_told_where_pretend_trackers_are_once_the_head_is_known() {
        let (mut server, mut hmd) = server_and_hmd();
        server.use_trackers(Trackers::pretend());
        assert_eq!(server.tracking(at(0)).trackers.count(), 0);

        hmd.send(&pose_with_head_at_x(1.0), 0).unwrap();
        server.step(at(0)).unwrap();

        let trackers = server.tracking(at(0)).trackers;
        assert_eq!(trackers.count(), 3);
        assert_eq!(trackers.of(TrackerRole::Waist).unwrap().position.x, 1.0);
    }

    #[test]
    fn without_trackers_games_are_told_of_none() {
        let (mut server, mut hmd) = server_and_hmd();

        hmd.send(&pose_with_head_at_x(1.0), 0).unwrap();
        server.step(at(0)).unwrap();

        assert_eq!(server.tracking(at(0)).trackers.count(), 0);
    }
}
