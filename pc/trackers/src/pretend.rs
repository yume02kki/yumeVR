use yume_common::{Pose, Position, Rotation, TrackerPoses, TrackerRole};

const WAIST_BELOW_HEAD: f32 = 0.65;
const FOOT_HEIGHT: f32 = 0.05;
const FOOT_TO_THE_SIDE: f32 = 0.12;

pub fn body_under(head: Pose) -> TrackerPoses {
    let turn = turn_to_the_left(head.rotation);
    let rotation = Rotation {
        x: 0.0,
        y: (turn / 2.0).sin(),
        z: 0.0,
        w: (turn / 2.0).cos(),
    };
    let right_x = turn.cos();
    let right_z = -turn.sin();
    let foot = |sideways: f32| Pose {
        position: Position {
            x: head.position.x + sideways * right_x,
            y: FOOT_HEIGHT,
            z: head.position.z + sideways * right_z,
        },
        rotation,
    };
    let waist = Pose {
        position: Position {
            x: head.position.x,
            y: head.position.y - WAIST_BELOW_HEAD,
            z: head.position.z,
        },
        rotation,
    };
    let mut poses = TrackerPoses::NONE;
    poses.set(TrackerRole::Waist, Some(waist));
    poses.set(TrackerRole::LeftFoot, Some(foot(-FOOT_TO_THE_SIDE)));
    poses.set(TrackerRole::RightFoot, Some(foot(FOOT_TO_THE_SIDE)));
    poses
}

fn turn_to_the_left(rotation: Rotation) -> f32 {
    let Rotation { x, y, z, w } = rotation;
    let sideways = 2.0 * (x * z + w * y);
    let forwards = 1.0 - 2.0 * (x * x + y * y);
    sideways.atan2(forwards)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_ROOT: f32 = std::f32::consts::FRAC_1_SQRT_2;

    fn head_at(x: f32, y: f32, z: f32, rotation: Rotation) -> Pose {
        Pose {
            position: Position { x, y, z },
            rotation,
        }
    }

    fn place(poses: &TrackerPoses, role: TrackerRole) -> (f32, f32, f32) {
        let position = poses.of(role).unwrap().position;
        (position.x, position.y, position.z)
    }

    fn assert_near(actual: (f32, f32, f32), expected: (f32, f32, f32)) {
        let close = (actual.0 - expected.0).abs() < 0.001
            && (actual.1 - expected.1).abs() < 0.001
            && (actual.2 - expected.2).abs() < 0.001;
        assert!(close, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn the_waist_hangs_under_the_head_and_the_feet_stand_on_the_floor() {
        let poses = body_under(head_at(1.0, 1.6, 2.0, Pose::IDENTITY.rotation));

        assert_near(place(&poses, TrackerRole::Waist), (1.0, 0.95, 2.0));
        assert_near(place(&poses, TrackerRole::LeftFoot), (0.88, 0.05, 2.0));
        assert_near(place(&poses, TrackerRole::RightFoot), (1.12, 0.05, 2.0));
    }

    #[test]
    fn the_body_turns_with_the_head() {
        let turned_left = Rotation {
            x: 0.0,
            y: HALF_ROOT,
            z: 0.0,
            w: HALF_ROOT,
        };

        let poses = body_under(head_at(0.0, 1.6, 0.0, turned_left));

        assert_near(place(&poses, TrackerRole::RightFoot), (0.0, 0.05, -0.12));
        assert_near(place(&poses, TrackerRole::LeftFoot), (0.0, 0.05, 0.12));
        let waist = poses.of(TrackerRole::Waist).unwrap().rotation;
        assert!((waist.y - HALF_ROOT).abs() < 0.001 && (waist.w - HALF_ROOT).abs() < 0.001);
    }

    #[test]
    fn looking_down_does_not_turn_or_tip_the_body() {
        let looking_down = Rotation {
            x: -0.38,
            y: 0.0,
            z: 0.0,
            w: 0.925,
        };

        let poses = body_under(head_at(0.0, 1.6, 0.0, looking_down));

        assert_eq!(
            poses.of(TrackerRole::Waist).unwrap().rotation,
            Pose::IDENTITY.rotation
        );
        assert_near(place(&poses, TrackerRole::RightFoot), (0.12, 0.05, 0.0));
    }
}
