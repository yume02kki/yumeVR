use yume_common::{Pose, Position, Rotation};

pub(crate) const HEAD_POSE_REQUEST: u8 = 1;
pub(crate) const HEAD_POSE_ANSWER_SIZE: usize = 29;

const TRACKED: u8 = 1;
const NOT_TRACKED: u8 = 0;

pub(crate) fn head_pose_answer(head: Option<Pose>) -> [u8; HEAD_POSE_ANSWER_SIZE] {
    let mut bytes = [0; HEAD_POSE_ANSWER_SIZE];
    let Some(pose) = head else {
        bytes[0] = NOT_TRACKED;
        return bytes;
    };
    bytes[0] = TRACKED;
    let numbers = [
        pose.position.x,
        pose.position.y,
        pose.position.z,
        pose.rotation.x,
        pose.rotation.y,
        pose.rotation.z,
        pose.rotation.w,
    ];
    for (index, number) in numbers.iter().enumerate() {
        let start = 1 + index * 4;
        bytes[start..start + 4].copy_from_slice(&number.to_le_bytes());
    }
    bytes
}

pub(crate) fn read_head_pose_answer(bytes: &[u8; HEAD_POSE_ANSWER_SIZE]) -> Option<Option<Pose>> {
    match bytes[0] {
        NOT_TRACKED => Some(None),
        TRACKED => Some(Some(Pose {
            position: Position {
                x: read_f32(bytes, 1),
                y: read_f32(bytes, 5),
                z: read_f32(bytes, 9),
            },
            rotation: Rotation {
                x: read_f32(bytes, 13),
                y: read_f32(bytes, 17),
                z: read_f32(bytes, 21),
                w: read_f32(bytes, 25),
            },
        })),
        _ => None,
    }
}

fn read_f32(bytes: &[u8], start: usize) -> f32 {
    let mut number = [0; 4];
    number.copy_from_slice(&bytes[start..start + 4]);
    f32::from_le_bytes(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Pose = Pose {
        position: Position {
            x: 0.5,
            y: 1.6,
            z: -0.25,
        },
        rotation: Rotation {
            x: 0.0,
            y: 0.6,
            z: 0.0,
            w: 0.8,
        },
    };

    #[test]
    fn a_tracked_head_round_trips() {
        let bytes = head_pose_answer(Some(SAMPLE));

        assert_eq!(bytes[0], 1);
        assert_eq!(read_head_pose_answer(&bytes), Some(Some(SAMPLE)));
    }

    #[test]
    fn a_head_that_is_not_tracked_round_trips() {
        let bytes = head_pose_answer(None);

        assert_eq!(bytes, [0; HEAD_POSE_ANSWER_SIZE]);
        assert_eq!(read_head_pose_answer(&bytes), Some(None));
    }

    #[test]
    fn an_answer_that_starts_with_an_unknown_byte_is_refused() {
        let mut bytes = head_pose_answer(Some(SAMPLE));
        bytes[0] = 7;

        assert_eq!(read_head_pose_answer(&bytes), None);
    }
}
