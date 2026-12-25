use crate::movement::{POSES_PER_SECOND, head_pose_at};
use yume_common::{ControllerState, HmdTime};
use yume_net::{Connection, NetError};
use yume_protocol::{Message, PoseMessage};

const NANOS_BETWEEN_POSES: u64 = 1_000_000_000 / POSES_PER_SECOND;

pub struct Mock {
    connection: Connection,
    poses_sent: u64,
    first_pose_time: Option<HmdTime>,
}

impl Mock {
    pub fn new(connection: Connection) -> Mock {
        Mock {
            connection,
            poses_sent: 0,
            first_pose_time: None,
        }
    }

    pub fn step(&mut self, now: HmdTime) -> Result<(), NetError> {
        self.receive_everything(now)?;
        if self.is_time_for_a_pose(now) {
            self.send_next_pose(now)?;
        }
        Ok(())
    }

    pub fn is_connected(&self, now: HmdTime) -> bool {
        self.connection.is_connected(now.as_nanos())
    }

    pub fn poses_sent(&self) -> u64 {
        self.poses_sent
    }

    fn receive_everything(&mut self, now: HmdTime) -> Result<(), NetError> {
        loop {
            match self.connection.poll(now.as_nanos()) {
                Ok(Some(_)) => {}
                Ok(None) => return Ok(()),
                Err(NetError::BadPacket(_)) => {}
                Err(error) => return Err(error),
            }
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

    fn send_next_pose(&mut self, now: HmdTime) -> Result<(), NetError> {
        let pose = PoseMessage {
            left_input: ControllerState::RELEASED,
            right_input: ControllerState::RELEASED,
            head: Some(head_pose_at(self.poses_sent)),
            left_controller: None,
            right_controller: None,
        };
        self.connection.send(&Message::Pose(pose), now.as_nanos())?;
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

    fn at(nanos: u64) -> HmdTime {
        HmdTime::from_nanos(nanos)
    }

    fn mock_and_pc() -> (Mock, Connection) {
        let (first, second) = FakeNetwork::new().links();
        let mock = Mock::new(Connection::new(Box::new(first)));
        (mock, Connection::new(Box::new(second)))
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
}
