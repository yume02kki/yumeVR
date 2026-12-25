use std::f32::consts::TAU;
use yume_common::{Pose, Position, Rotation};

pub const POSES_PER_SECOND: u64 = 90;

const POSES_PER_CIRCLE: u64 = POSES_PER_SECOND * 4;
const CIRCLE_RADIUS_METRES: f32 = 0.3;
const HEAD_HEIGHT_METRES: f32 = 1.6;

pub fn head_pose_at(pose_number: u64) -> Pose {
    let step = (pose_number % POSES_PER_CIRCLE) as f32;
    let angle = step / POSES_PER_CIRCLE as f32 * TAU;
    Pose {
        position: Position {
            x: CIRCLE_RADIUS_METRES * angle.sin(),
            y: HEAD_HEIGHT_METRES,
            z: -CIRCLE_RADIUS_METRES * angle.cos(),
        },
        rotation: Rotation {
            x: 0.0,
            y: (angle / 2.0).sin(),
            z: 0.0,
            w: (angle / 2.0).cos(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.0001
    }

    #[test]
    fn the_head_starts_in_front_of_the_centre_looking_straight() {
        let pose = head_pose_at(0);

        assert!(is_close(pose.position.x, 0.0));
        assert!(is_close(pose.position.y, 1.6));
        assert!(is_close(pose.position.z, -0.3));
        assert_eq!(pose.rotation, Pose::IDENTITY.rotation);
    }

    #[test]
    fn a_quarter_of_the_way_round_it_is_to_the_right() {
        let pose = head_pose_at(POSES_PER_CIRCLE / 4);

        assert!(is_close(pose.position.x, 0.3));
        assert!(is_close(pose.position.z, 0.0));
    }

    #[test]
    fn the_same_pose_number_always_gives_the_same_pose() {
        for pose_number in [0, 1, 89, 90, 1234] {
            assert_eq!(head_pose_at(pose_number), head_pose_at(pose_number));
        }
    }

    #[test]
    fn the_movement_repeats_after_one_circle() {
        assert_eq!(head_pose_at(7), head_pose_at(7 + POSES_PER_CIRCLE));
    }

    #[test]
    fn the_rotation_always_has_length_one() {
        for pose_number in 0..POSES_PER_CIRCLE {
            let rotation = head_pose_at(pose_number).rotation;
            let length = (rotation.y * rotation.y + rotation.w * rotation.w).sqrt();

            assert!(is_close(length, 1.0));
        }
    }
}
