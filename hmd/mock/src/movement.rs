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

const POSES_PER_SQUEEZE_CYCLE: u64 = POSES_PER_SECOND * 2;
const POSES_SQUEEZED: u64 = POSES_PER_SECOND / 2;
const HAND_SIDEWAYS_METRES: f32 = 0.2;
const HAND_BELOW_HEAD_METRES: f32 = 0.3;
const HAND_FORWARD_METRES: f32 = 0.4;

pub fn left_hand_pose_at(pose_number: u64) -> Pose {
    hand_pose_at(pose_number, -HAND_SIDEWAYS_METRES)
}

pub fn right_hand_pose_at(pose_number: u64) -> Pose {
    hand_pose_at(pose_number, HAND_SIDEWAYS_METRES)
}

pub fn right_grip_at(pose_number: u64) -> f32 {
    if pose_number % POSES_PER_SQUEEZE_CYCLE < POSES_SQUEEZED {
        1.0
    } else {
        0.0
    }
}

fn hand_pose_at(pose_number: u64, sideways: f32) -> Pose {
    let head = head_pose_at(pose_number);
    let step = (pose_number % POSES_PER_CIRCLE) as f32;
    let angle = step / POSES_PER_CIRCLE as f32 * TAU;
    let forward = -HAND_FORWARD_METRES;
    Pose {
        position: Position {
            x: head.position.x + sideways * angle.cos() + forward * angle.sin(),
            y: head.position.y - HAND_BELOW_HEAD_METRES,
            z: head.position.z - sideways * angle.sin() + forward * angle.cos(),
        },
        rotation: head.rotation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_the_start_the_hands_are_in_front_of_the_head_and_to_each_side() {
        let head = head_pose_at(0);
        let left = left_hand_pose_at(0);
        let right = right_hand_pose_at(0);

        assert!(is_close(left.position.x, head.position.x - 0.2));
        assert!(is_close(right.position.x, head.position.x + 0.2));
        assert!(is_close(left.position.y, head.position.y - 0.3));
        assert!(is_close(right.position.z, head.position.z - 0.4));
        assert_eq!(left.rotation, head.rotation);
    }

    #[test]
    fn the_hands_stay_the_same_distance_from_the_head_all_the_way_round() {
        for pose_number in [0, 45, 90, 200, 359] {
            let head = head_pose_at(pose_number);
            let hand = right_hand_pose_at(pose_number);
            let x = hand.position.x - head.position.x;
            let z = hand.position.z - head.position.z;

            assert!(is_close(
                (x * x + z * z).sqrt(),
                (0.2f32 * 0.2 + 0.4 * 0.4).sqrt()
            ));
        }
    }

    #[test]
    fn the_right_hand_squeezes_for_half_a_second_every_two_seconds() {
        assert_eq!(right_grip_at(0), 1.0);
        assert_eq!(right_grip_at(44), 1.0);
        assert_eq!(right_grip_at(45), 0.0);
        assert_eq!(right_grip_at(179), 0.0);
        assert_eq!(right_grip_at(180), 1.0);
    }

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
