use crate::{ClockCheck, PacketLink, compare_clocks};
use std::io;
use yume_pairing::Session;
use yume_protocol::{Assembler, Message, PacketError, Pong, Received, split_into_packets};

pub const DEFAULT_UDP_PORT: u16 = 9944;
pub const PING_INTERVAL_NANOS: u64 = 1_000_000_000;
pub const SILENCE_LIMIT_NANOS: u64 = 3_000_000_000;

#[derive(Debug)]
pub enum NetError {
    Io(io::Error),
    MessageTooLong,
    BadPacket(PacketError),
}

pub struct Connection {
    link: Box<dyn PacketLink + Send>,
    assembler: Assembler,
    next_counter: u32,
    last_heard_nanos: Option<u64>,
    last_ping_nanos: Option<u64>,
    clock_check: Option<ClockCheck>,
    session: Option<Session>,
    only_sealed: bool,
    refused_messages: u64,
}

impl Connection {
    pub fn new(link: Box<dyn PacketLink + Send>) -> Connection {
        Connection {
            link,
            assembler: Assembler::new(),
            next_counter: 1,
            last_heard_nanos: None,
            last_ping_nanos: None,
            clock_check: None,
            session: None,
            only_sealed: false,
            refused_messages: 0,
        }
    }

    pub fn accept_only_sealed(&mut self, only_sealed: bool) {
        self.only_sealed = only_sealed;
    }

    pub fn start_session(&mut self, session: Session) {
        self.session = Some(session);
        self.assembler.forget_unfinished();
    }

    pub fn end_session(&mut self) {
        self.session = None;
        self.assembler.forget_unfinished();
    }

    pub fn is_sealed(&self) -> bool {
        self.session.is_some()
    }

    pub fn refused_messages(&self) -> u64 {
        self.refused_messages
    }

    pub fn send(&mut self, message: &Message, now_nanos: u64) -> Result<(), NetError> {
        let counter = self.next_counter;
        self.next_counter = self.next_counter.wrapping_add(1);
        let Some(message) = self.sealed_if_needed(message, counter, now_nanos) else {
            return Ok(());
        };
        let Ok(packets) = split_into_packets(&message, counter, now_nanos) else {
            return Err(NetError::MessageTooLong);
        };
        for packet in &packets {
            self.link.send(packet).map_err(NetError::Io)?;
        }
        Ok(())
    }

    pub fn poll(&mut self, now_nanos: u64) -> Result<Option<Received>, NetError> {
        self.send_ping_if_due(now_nanos)?;
        loop {
            let Some(packet) = self.link.receive().map_err(NetError::Io)? else {
                return Ok(None);
            };
            if self.has_gone_silent(now_nanos) {
                self.assembler.forget_unfinished();
                self.clock_check = None;
            }
            let added = self.assembler.add_packet(&packet);
            let Some(received) = added.map_err(NetError::BadPacket)? else {
                if self.takes_plain_messages() {
                    self.last_heard_nanos = Some(now_nanos);
                }
                continue;
            };
            let Some(received) = self.opened(received) else {
                self.refused_messages += 1;
                continue;
            };
            if received.message.message_type().is_sent_before_a_session() {
                return Ok(Some(received));
            }
            self.last_heard_nanos = Some(now_nanos);
            match received.message {
                Message::Ping => self.answer_ping(received.timestamp_nanos, now_nanos)?,
                Message::Pong(pong) => self.note_pong(pong, received.timestamp_nanos, now_nanos),
                _ => return Ok(Some(received)),
            }
        }
    }

    pub fn is_connected(&self, now_nanos: u64) -> bool {
        match self.last_heard_nanos {
            Some(last_heard_nanos) => {
                now_nanos.saturating_sub(last_heard_nanos) < SILENCE_LIMIT_NANOS
            }
            None => false,
        }
    }

    fn takes_plain_messages(&self) -> bool {
        self.session.is_none() && !self.only_sealed
    }

    fn sealed_if_needed(&self, message: &Message, counter: u32, now_nanos: u64) -> Option<Message> {
        let message_type = message.message_type();
        if message_type.is_sent_before_a_session() {
            return Some(message.clone());
        }
        let Some(session) = &self.session else {
            return match self.only_sealed {
                true => None,
                false => Some(message.clone()),
            };
        };
        let body = message.body_to_bytes();
        Some(Message::Sealed {
            message_type,
            sealed_body: session.seal(message_type, counter, now_nanos, &body),
        })
    }

    fn opened(&mut self, received: Received) -> Option<Received> {
        let Message::Sealed {
            message_type,
            sealed_body,
        } = &received.message
        else {
            let before_a_session = received.message.message_type().is_sent_before_a_session();
            return match before_a_session || self.takes_plain_messages() {
                true => Some(received),
                false => None,
            };
        };
        let session = self.session.as_mut()?;
        let body = session.open(
            *message_type,
            received.counter,
            received.timestamp_nanos,
            sealed_body,
        )?;
        let message = Message::from_body(*message_type, &body).ok()?;
        Some(Received {
            counter: received.counter,
            timestamp_nanos: received.timestamp_nanos,
            message,
        })
    }

    fn has_gone_silent(&self, now_nanos: u64) -> bool {
        self.last_heard_nanos.is_some() && !self.is_connected(now_nanos)
    }

    pub fn clock_check(&self) -> Option<ClockCheck> {
        self.clock_check
    }

    pub fn incomplete_messages(&self) -> u64 {
        self.assembler.dropped_incomplete()
    }

    fn send_ping_if_due(&mut self, now_nanos: u64) -> Result<(), NetError> {
        if let Some(last_ping_nanos) = self.last_ping_nanos
            && now_nanos.saturating_sub(last_ping_nanos) < PING_INTERVAL_NANOS
        {
            return Ok(());
        }
        self.last_ping_nanos = Some(now_nanos);
        self.send(&Message::Ping, now_nanos)
    }

    fn answer_ping(&mut self, ping_sent_nanos: u64, now_nanos: u64) -> Result<(), NetError> {
        let pong = Pong {
            ping_sent_nanos,
            ping_arrived_nanos: now_nanos,
        };
        self.send(&Message::Pong(pong), now_nanos)
    }

    fn note_pong(&mut self, pong: Pong, pong_sent_nanos: u64, now_nanos: u64) {
        if pong.ping_sent_nanos > now_nanos {
            return;
        }
        self.clock_check = Some(compare_clocks(
            pong.ping_sent_nanos,
            pong.ping_arrived_nanos,
            pong_sent_nanos,
            now_nanos,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FakeLink, FakeNetwork};
    use yume_common::Pose;
    use yume_pairing::{PairKey, Side};
    use yume_protocol::{
        Controller, HEADER_SIZE, Header, MessageType, PairStart, Vibration, VideoFrame,
    };

    const SECOND: u64 = 1_000_000_000;

    fn connected_pair(network: &FakeNetwork) -> (Connection, Connection) {
        let (first, second) = network.links();
        let mut pc = Connection::new(Box::new(first));
        let mut hmd = Connection::new(Box::new(second));
        assert!(hmd.poll(0).unwrap().is_none());
        assert!(pc.poll(0).unwrap().is_none());
        assert!(hmd.poll(0).unwrap().is_none());
        assert!(pc.poll(0).unwrap().is_none());
        (pc, hmd)
    }

    fn connection_and_raw_link() -> (Connection, FakeLink) {
        let (first, second) = FakeNetwork::new().links();
        (Connection::new(Box::new(first)), second)
    }

    fn vibration() -> Message {
        Message::Vibration(Vibration {
            controller: Controller::Left,
            strength: 1.0,
            length_millis: 50,
        })
    }

    fn video_frame(fill: u8) -> Message {
        Message::VideoFrame(VideoFrame {
            number: 0,
            head_pose: Pose::IDENTITY,
            h264: vec![fill; 5000],
        })
    }

    #[test]
    fn a_message_sent_by_one_side_arrives_at_the_other() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        pc.send(&vibration(), 10).unwrap();
        let received = hmd.poll(20).unwrap().unwrap();

        assert_eq!(received.message, vibration());
        assert_eq!(received.timestamp_nanos, 10);
        assert!(hmd.poll(20).unwrap().is_none());
    }

    #[test]
    fn each_message_gets_the_next_counter() {
        let (mut connection, mut raw) = connection_and_raw_link();

        connection.send(&vibration(), 0).unwrap();
        connection.send(&vibration(), 0).unwrap();
        let first = Header::from_bytes(&raw.receive().unwrap().unwrap()).unwrap();
        let second = Header::from_bytes(&raw.receive().unwrap().unwrap()).unwrap();

        assert_eq!(second.counter, first.counter + 1);
    }

    #[test]
    fn a_big_message_arrives_whole() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        pc.send(&video_frame(7), 10).unwrap();

        assert_eq!(hmd.poll(20).unwrap().unwrap().message, video_frame(7));
        assert_eq!(hmd.incomplete_messages(), 0);
    }

    #[test]
    fn a_big_message_that_lost_a_packet_is_reported_as_incomplete() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        network.lose_next_packets(1);
        pc.send(&video_frame(7), 10).unwrap();
        assert!(hmd.poll(20).unwrap().is_none());
        pc.send(&video_frame(8), 30).unwrap();

        assert_eq!(hmd.poll(40).unwrap().unwrap().message, video_frame(8));
        assert_eq!(hmd.incomplete_messages(), 1);
    }

    #[test]
    fn a_lost_video_packet_does_not_delay_the_next_message() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        network.lose_next_packets(1);
        pc.send(&video_frame(7), 10).unwrap();
        pc.send(&vibration(), 11).unwrap();

        assert_eq!(hmd.poll(20).unwrap().unwrap().message, vibration());
    }

    #[test]
    fn nobody_is_connected_before_the_first_packet() {
        let (connection, _raw) = connection_and_raw_link();

        assert!(!connection.is_connected(0));
    }

    #[test]
    fn three_seconds_of_silence_means_the_other_side_is_gone() {
        let network = FakeNetwork::new();
        let (pc, _hmd) = connected_pair(&network);

        assert!(pc.is_connected(0));
        assert!(pc.is_connected(3 * SECOND - 1));
        assert!(!pc.is_connected(3 * SECOND));
    }

    #[test]
    fn the_connection_comes_back_when_packets_return() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        network.set_unplugged(true);
        hmd.poll(4 * SECOND).unwrap();
        pc.poll(4 * SECOND).unwrap();
        assert!(!pc.is_connected(4 * SECOND));

        network.set_unplugged(false);
        hmd.poll(6 * SECOND).unwrap();
        pc.poll(6 * SECOND).unwrap();
        assert!(pc.is_connected(6 * SECOND));
    }

    #[test]
    fn after_a_silence_the_other_side_may_start_counting_from_one_again() {
        let (mut connection, mut raw) = connection_and_raw_link();
        let before = split_into_packets(&video_frame(7), 500, 0).unwrap();
        let after = split_into_packets(&video_frame(8), 1, 0).unwrap();

        raw.send(&before[0]).unwrap();
        assert!(connection.poll(0).unwrap().is_none());
        for packet in &after {
            raw.send(packet).unwrap();
        }

        let received = connection.poll(4 * SECOND).unwrap().unwrap();
        assert_eq!(received.message, video_frame(8));
    }

    #[test]
    fn after_a_silence_the_old_clock_check_is_thrown_away() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);
        assert!(pc.clock_check().is_some());

        hmd.send(&vibration(), 4 * SECOND).unwrap();
        pc.poll(4 * SECOND).unwrap();

        assert_eq!(pc.clock_check(), None);
    }

    #[test]
    fn a_ping_goes_out_about_once_a_second() {
        let (mut connection, mut raw) = connection_and_raw_link();

        for now_nanos in [0, SECOND / 2, SECOND - 1, SECOND, SECOND + 1, 2 * SECOND] {
            connection.poll(now_nanos).unwrap();
        }
        let mut pings = 0;
        while let Some(packet) = raw.receive().unwrap() {
            assert_eq!(
                Header::from_bytes(&packet).unwrap().message_type,
                MessageType::Ping
            );
            pings += 1;
        }

        assert_eq!(pings, 3);
    }

    #[test]
    fn pings_and_pongs_are_handled_inside_and_never_handed_out() {
        let network = FakeNetwork::new();
        let (mut pc, mut hmd) = connected_pair(&network);

        for now_nanos in [SECOND, 2 * SECOND, 3 * SECOND] {
            assert!(hmd.poll(now_nanos).unwrap().is_none());
            assert!(pc.poll(now_nanos).unwrap().is_none());
        }
    }

    #[test]
    fn the_clocks_are_compared_after_the_first_pong() {
        let (first, second) = FakeNetwork::new().links();
        let mut pc = Connection::new(Box::new(first));
        let mut hmd = Connection::new(Box::new(second));
        let hmd_clock_is_ahead_by = 5 * SECOND;

        assert_eq!(pc.clock_check(), None);
        pc.poll(1_000).unwrap();
        hmd.poll(1_010 + hmd_clock_is_ahead_by).unwrap();
        pc.poll(1_020).unwrap();

        let check = pc.clock_check().unwrap();
        assert_eq!(check.their_clock_minus_ours_nanos, 5 * SECOND as i64);
        assert_eq!(check.round_trip_nanos, 20);
    }

    #[test]
    fn a_bad_packet_is_reported_and_the_next_one_still_works() {
        let (mut connection, mut raw) = connection_and_raw_link();
        connection.poll(0).unwrap();

        raw.send(&[1, 2, 3]).unwrap();
        let result = connection.poll(1);
        assert!(matches!(result, Err(NetError::BadPacket(_))));

        let good_packet = split_into_packets(&vibration(), 1, 0).unwrap().remove(0);
        raw.send(&good_packet).unwrap();
        assert_eq!(connection.poll(2).unwrap().unwrap().message, vibration());
    }

    const PAIR_KEY: PairKey = PairKey([3; 32]);

    fn session(side: Side) -> Session {
        Session::new(&PAIR_KEY, &[1; 16], &[2; 16], side)
    }

    fn pair_start() -> Message {
        Message::PairStart(PairStart {
            hmd_id: [1; 16],
            spake: [2; 33],
        })
    }

    #[test]
    fn two_sides_in_a_session_talk_as_before() {
        let (mut pc, mut hmd) = connected_pair(&FakeNetwork::new());
        pc.start_session(session(Side::Pc));
        hmd.start_session(session(Side::Hmd));

        pc.send(&video_frame(7), SECOND).unwrap();
        let received = hmd.poll(SECOND).unwrap().unwrap();

        assert_eq!(received.message, video_frame(7));
        assert!(hmd.is_connected(SECOND));
        assert!(hmd.is_sealed());
    }

    #[test]
    fn the_clocks_are_still_compared_in_a_session() {
        let (first, second) = FakeNetwork::new().links();
        let mut pc = Connection::new(Box::new(first));
        let mut hmd = Connection::new(Box::new(second));
        pc.start_session(session(Side::Pc));
        hmd.start_session(session(Side::Hmd));

        hmd.poll(0).unwrap();
        pc.poll(0).unwrap();
        hmd.poll(0).unwrap();

        assert!(hmd.clock_check().is_some());
    }

    #[test]
    fn a_message_in_a_session_is_sealed_on_the_wire() {
        let (mut connection, mut raw) = connection_and_raw_link();
        connection.start_session(session(Side::Pc));

        connection.send(&vibration(), 0).unwrap();
        let packet = raw.receive().unwrap().unwrap();

        let header = Header::from_bytes(&packet).unwrap();
        assert!(header.sealed);
        assert_eq!(header.message_type, MessageType::Vibration);
        assert_eq!(usize::from(header.payload_length), 7 + 16);
        assert_ne!(
            packet[HEADER_SIZE..HEADER_SIZE + 7],
            vibration().body_to_bytes()
        );
    }

    #[test]
    fn a_plain_message_is_refused_once_a_session_has_started() {
        let (mut pc, mut hmd) = connected_pair(&FakeNetwork::new());
        pc.start_session(session(Side::Pc));

        hmd.send(&vibration(), 0).unwrap();

        assert!(pc.poll(0).unwrap().is_none());
        assert_eq!(pc.refused_messages(), 1);
    }

    #[test]
    fn a_sealed_message_from_another_session_is_refused() {
        let (mut pc, mut hmd) = connected_pair(&FakeNetwork::new());
        pc.start_session(session(Side::Pc));
        hmd.start_session(Session::new(&PAIR_KEY, &[9; 16], &[2; 16], Side::Hmd));

        hmd.send(&vibration(), 0).unwrap();

        assert!(pc.poll(0).unwrap().is_none());
        assert_eq!(pc.refused_messages(), 1);
    }

    #[test]
    fn a_side_that_takes_only_sealed_messages_ignores_plain_ones() {
        let (first, second) = FakeNetwork::new().links();
        let mut pc = Connection::new(Box::new(first));
        let mut hmd = Connection::new(Box::new(second));
        pc.accept_only_sealed(true);

        hmd.send(&vibration(), 0).unwrap();

        assert!(pc.poll(0).unwrap().is_none());
        assert!(!pc.is_connected(0));
    }

    #[test]
    fn a_side_that_takes_only_sealed_messages_sends_nothing_without_a_session() {
        let (mut connection, mut raw) = connection_and_raw_link();
        connection.accept_only_sealed(true);

        connection.poll(0).unwrap();
        connection.send(&video_frame(1), 0).unwrap();

        assert!(raw.receive().unwrap().is_none());
    }

    #[test]
    fn pairing_messages_pass_without_a_session_and_do_not_count_as_connected() {
        let (first, second) = FakeNetwork::new().links();
        let mut pc = Connection::new(Box::new(first));
        let mut hmd = Connection::new(Box::new(second));
        pc.accept_only_sealed(true);
        hmd.accept_only_sealed(true);

        hmd.send(&pair_start(), 0).unwrap();
        let received = pc.poll(0).unwrap().unwrap();

        assert_eq!(received.message, pair_start());
        assert!(!pc.is_connected(0));
    }

    #[test]
    fn ending_the_session_goes_back_to_plain_messages() {
        let (mut pc, mut hmd) = connected_pair(&FakeNetwork::new());
        pc.start_session(session(Side::Pc));
        hmd.start_session(session(Side::Hmd));
        pc.end_session();
        hmd.end_session();

        hmd.send(&vibration(), 0).unwrap();

        assert_eq!(pc.poll(0).unwrap().unwrap().message, vibration());
        assert!(!pc.is_sealed());
    }
}
