use crate::bytes::read_f32;
use yume_common::{Pose, Position, Rotation};

pub const POSE_SIZE: usize = 28;

pub(crate) fn pose_to_bytes(pose: &Pose) -> [u8; POSE_SIZE] {
    let mut bytes = [0; POSE_SIZE];
    bytes[0..4].copy_from_slice(&pose.position.x.to_le_bytes());
    bytes[4..8].copy_from_slice(&pose.position.y.to_le_bytes());
    bytes[8..12].copy_from_slice(&pose.position.z.to_le_bytes());
    bytes[12..16].copy_from_slice(&pose.rotation.x.to_le_bytes());
    bytes[16..20].copy_from_slice(&pose.rotation.y.to_le_bytes());
    bytes[20..24].copy_from_slice(&pose.rotation.z.to_le_bytes());
    bytes[24..28].copy_from_slice(&pose.rotation.w.to_le_bytes());
    bytes
}

pub(crate) fn read_pose(bytes: &[u8], start: usize) -> Pose {
    Pose {
        position: Position {
            x: read_f32(bytes, start),
            y: read_f32(bytes, start + 4),
            z: read_f32(bytes, start + 8),
        },
        rotation: Rotation {
            x: read_f32(bytes, start + 12),
            y: read_f32(bytes, start + 16),
            z: read_f32(bytes, start + 20),
            w: read_f32(bytes, start + 24),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Pose = Pose {
        position: Position {
            x: 1.0,
            y: 2.0,
            z: -0.5,
        },
        rotation: Rotation {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        },
    };

    const SAMPLE_BYTES: [u8; POSE_SIZE] = [
        0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 0, 191, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63,
    ];

    #[test]
    fn a_pose_is_position_then_rotation() {
        assert_eq!(pose_to_bytes(&SAMPLE), SAMPLE_BYTES);
    }

    #[test]
    fn a_pose_reads_back_from_the_middle_of_a_body() {
        let mut body = vec![9, 9, 9];
        body.extend_from_slice(&SAMPLE_BYTES);

        assert_eq!(read_pose(&body, 3), SAMPLE);
    }
}
