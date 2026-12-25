use crate::status::Status;
use yume_common::PcTime;
use yume_net::{Connection, NetError};
use yume_protocol::{Message, PoseMessage, Received};

pub struct Server {
    connection: Connection,
    newest_pose: Option<PoseMessage>,
    newest_pose_counter: Option<u32>,
    bad_packets: u64,
}

impl Server {
    pub fn new(connection: Connection) -> Server {
        Server {
            connection,
            newest_pose: None,
            newest_pose_counter: None,
            bad_packets: 0,
        }
    }

    pub fn step(&mut self, now: PcTime) -> Result<(), NetError> {
        if !self.connection.is_connected(now.as_nanos()) {
            self.newest_pose = None;
            self.newest_pose_counter = None;
        }
        loop {
            match self.connection.poll(now.as_nanos()) {
                Ok(Some(received)) => self.handle(received),
                Ok(None) => return Ok(()),
                Err(NetError::BadPacket(_)) => self.bad_packets += 1,
                Err(error) => return Err(error),
            }
        }
    }

    pub fn status(&self, now: PcTime) -> Status {
        let hmd_connected = self.connection.is_connected(now.as_nanos());
        let mut head = None;
        if let Some(pose) = self.newest_pose
            && hmd_connected
        {
            head = pose.head;
        }
        Status {
            hmd_connected,
            clock_check: self.connection.clock_check(),
            head,
            bad_packets: self.bad_packets,
        }
    }

    fn handle(&mut self, received: Received) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::{ControllerState, Pose};
    use yume_net::{FakeLink, FakeNetwork, PacketLink};
    use yume_protocol::split_into_packets;

    const SECOND: u64 = 1_000_000_000;

    fn at(nanos: u64) -> PcTime {
        PcTime::from_nanos(nanos)
    }

    fn server_and_raw_hmd_link() -> (Server, FakeLink) {
        let (first, second) = FakeNetwork::new().links();
        (Server::new(Connection::new(Box::new(first))), second)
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
}
