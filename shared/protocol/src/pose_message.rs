use crate::BodyError;
use crate::controller_input::{
    CONTROLLER_INPUT_SIZE, controller_state_to_bytes, read_controller_state,
};
use crate::pose_bytes::{POSE_SIZE, pose_to_bytes, read_pose};
use yume_common::{ControllerState, Pose};

const HEAD: u8 = 0;
const LEFT_CONTROLLER: u8 = 1;
const RIGHT_CONTROLLER: u8 = 2;

const DEVICE_COUNT_AT: usize = 2 * CONTROLLER_INPUT_SIZE;
const FIRST_DEVICE_AT: usize = DEVICE_COUNT_AT + 1;
const DEVICE_SIZE: usize = 1 + POSE_SIZE;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseMessage {
    pub left_input: ControllerState,
    pub right_input: ControllerState,
    pub head: Option<Pose>,
    pub left_controller: Option<Pose>,
    pub right_controller: Option<Pose>,
}

impl PoseMessage {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&controller_state_to_bytes(&self.left_input));
        bytes.extend_from_slice(&controller_state_to_bytes(&self.right_input));
        bytes.push(0);
        add_device(&mut bytes, HEAD, self.head);
        add_device(&mut bytes, LEFT_CONTROLLER, self.left_controller);
        add_device(&mut bytes, RIGHT_CONTROLLER, self.right_controller);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<PoseMessage, BodyError> {
        if bytes.len() < FIRST_DEVICE_AT {
            return Err(BodyError::WrongLength);
        }
        let device_count = usize::from(bytes[DEVICE_COUNT_AT]);
        if bytes.len() != FIRST_DEVICE_AT + device_count * DEVICE_SIZE {
            return Err(BodyError::WrongLength);
        }
        let mut message = PoseMessage {
            left_input: read_controller_state(bytes, 0),
            right_input: read_controller_state(bytes, CONTROLLER_INPUT_SIZE),
            head: None,
            left_controller: None,
            right_controller: None,
        };
        for device_number in 0..device_count {
            let start = FIRST_DEVICE_AT + device_number * DEVICE_SIZE;
            let pose = read_pose(bytes, start + 1);
            match bytes[start] {
                HEAD => message.head = Some(pose),
                LEFT_CONTROLLER => message.left_controller = Some(pose),
                RIGHT_CONTROLLER => message.right_controller = Some(pose),
                _ => {}
            }
        }
        Ok(message)
    }
}

fn add_device(bytes: &mut Vec<u8>, device: u8, pose: Option<Pose>) {
    let Some(pose) = pose else {
        return;
    };
    bytes[DEVICE_COUNT_AT] += 1;
    bytes.push(device);
    bytes.extend_from_slice(&pose_to_bytes(&pose));
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYTHING_TRACKED: PoseMessage = PoseMessage {
        left_input: ControllerState::RELEASED,
        right_input: ControllerState::RELEASED,
        head: Some(Pose::IDENTITY),
        left_controller: Some(Pose::IDENTITY),
        right_controller: Some(Pose::IDENTITY),
    };

    #[test]
    fn a_head_and_two_controllers_take_128_bytes() {
        assert_eq!(EVERYTHING_TRACKED.to_bytes().len(), 128);
    }

    #[test]
    fn everything_tracked_round_trips() {
        let bytes = EVERYTHING_TRACKED.to_bytes();

        assert_eq!(PoseMessage::from_bytes(&bytes), Ok(EVERYTHING_TRACKED));
    }

    #[test]
    fn a_device_that_is_not_tracked_is_left_out() {
        let message = PoseMessage {
            left_controller: None,
            ..EVERYTHING_TRACKED
        };
        let bytes = message.to_bytes();

        assert_eq!(bytes.len(), 128 - 29);
        assert_eq!(bytes[DEVICE_COUNT_AT], 2);
        assert_eq!(bytes[FIRST_DEVICE_AT], HEAD);
        assert_eq!(bytes[FIRST_DEVICE_AT + DEVICE_SIZE], RIGHT_CONTROLLER);
        assert_eq!(PoseMessage::from_bytes(&bytes), Ok(message));
    }

    #[test]
    fn nothing_tracked_still_carries_the_buttons() {
        let mut message = PoseMessage {
            head: None,
            left_controller: None,
            right_controller: None,
            ..EVERYTHING_TRACKED
        };
        message.right_input.primary_button = true;
        let bytes = message.to_bytes();

        assert_eq!(bytes.len(), 41);
        assert_eq!(PoseMessage::from_bytes(&bytes), Ok(message));
    }

    #[test]
    fn a_device_this_version_does_not_know_is_skipped() {
        let mut bytes = EVERYTHING_TRACKED.to_bytes();
        bytes[FIRST_DEVICE_AT + DEVICE_SIZE] = 3;
        let expected = PoseMessage {
            left_controller: None,
            ..EVERYTHING_TRACKED
        };

        assert_eq!(PoseMessage::from_bytes(&bytes), Ok(expected));
    }

    #[test]
    fn a_cut_off_body_is_refused() {
        let bytes = EVERYTHING_TRACKED.to_bytes();

        assert_eq!(PoseMessage::from_bytes(&[]), Err(BodyError::WrongLength));
        assert_eq!(
            PoseMessage::from_bytes(&bytes[..40]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(
            PoseMessage::from_bytes(&bytes[..127]),
            Err(BodyError::WrongLength)
        );
    }

    #[test]
    fn a_device_count_that_does_not_match_the_length_is_refused() {
        let mut bytes = EVERYTHING_TRACKED.to_bytes();
        bytes[DEVICE_COUNT_AT] = 255;

        assert_eq!(PoseMessage::from_bytes(&bytes), Err(BodyError::WrongLength));
    }
}
