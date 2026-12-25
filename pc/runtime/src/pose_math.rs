use openxr_sys as xr;
use yume_common::{Pose, Position, Rotation};

pub fn from_common(pose: Pose) -> xr::Posef {
    xr::Posef {
        orientation: xr::Quaternionf {
            x: pose.rotation.x,
            y: pose.rotation.y,
            z: pose.rotation.z,
            w: pose.rotation.w,
        },
        position: xr::Vector3f {
            x: pose.position.x,
            y: pose.position.y,
            z: pose.position.z,
        },
    }
}

pub fn to_common(pose: xr::Posef) -> Pose {
    Pose {
        position: Position {
            x: pose.position.x,
            y: pose.position.y,
            z: pose.position.z,
        },
        rotation: Rotation {
            x: pose.orientation.x,
            y: pose.orientation.y,
            z: pose.orientation.z,
            w: pose.orientation.w,
        },
    }
}

pub fn combine(parent: xr::Posef, child: xr::Posef) -> xr::Posef {
    let moved = rotate(parent.orientation, child.position);
    xr::Posef {
        orientation: multiply(parent.orientation, child.orientation),
        position: xr::Vector3f {
            x: parent.position.x + moved.x,
            y: parent.position.y + moved.y,
            z: parent.position.z + moved.z,
        },
    }
}

pub fn inverse(pose: xr::Posef) -> xr::Posef {
    let turned_back = xr::Quaternionf {
        x: -pose.orientation.x,
        y: -pose.orientation.y,
        z: -pose.orientation.z,
        w: pose.orientation.w,
    };
    let backwards = xr::Vector3f {
        x: -pose.position.x,
        y: -pose.position.y,
        z: -pose.position.z,
    };
    xr::Posef {
        orientation: turned_back,
        position: rotate(turned_back, backwards),
    }
}

fn multiply(a: xr::Quaternionf, b: xr::Quaternionf) -> xr::Quaternionf {
    xr::Quaternionf {
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    }
}

fn rotate(rotation: xr::Quaternionf, point: xr::Vector3f) -> xr::Vector3f {
    let axis = xr::Vector3f {
        x: rotation.x,
        y: rotation.y,
        z: rotation.z,
    };
    let first = cross(axis, point);
    let inner = xr::Vector3f {
        x: first.x + rotation.w * point.x,
        y: first.y + rotation.w * point.y,
        z: first.z + rotation.w * point.z,
    };
    let second = cross(axis, inner);
    xr::Vector3f {
        x: point.x + 2.0 * second.x,
        y: point.y + 2.0 * second.y,
        z: point.z + 2.0 * second.z,
    }
}

fn cross(a: xr::Vector3f, b: xr::Vector3f) -> xr::Vector3f {
    xr::Vector3f {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

#[cfg(test)]
pub mod test_poses {
    use super::*;

    pub const HALF_TURN_LEFT: xr::Quaternionf = xr::Quaternionf {
        x: 0.0,
        y: std::f32::consts::FRAC_1_SQRT_2,
        z: 0.0,
        w: std::f32::consts::FRAC_1_SQRT_2,
    };

    pub fn at(x: f32, y: f32, z: f32) -> xr::Posef {
        xr::Posef {
            orientation: xr::Quaternionf::IDENTITY,
            position: xr::Vector3f { x, y, z },
        }
    }

    pub fn facing_left_at(x: f32, y: f32, z: f32) -> xr::Posef {
        xr::Posef {
            orientation: HALF_TURN_LEFT,
            position: xr::Vector3f { x, y, z },
        }
    }

    pub fn assert_close(actual: xr::Posef, expected: xr::Posef) {
        let numbers = [
            (actual.position.x, expected.position.x),
            (actual.position.y, expected.position.y),
            (actual.position.z, expected.position.z),
            (actual.orientation.x, expected.orientation.x),
            (actual.orientation.y, expected.orientation.y),
            (actual.orientation.z, expected.orientation.z),
            (actual.orientation.w, expected.orientation.w),
        ];
        for (actual_number, expected_number) in numbers {
            assert!(
                (actual_number - expected_number).abs() < 0.0001,
                "{actual:?} is not close to {expected:?}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_poses::*;
    use super::*;

    #[test]
    fn a_common_pose_keeps_its_numbers() {
        let pose = Pose {
            position: Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            rotation: Rotation {
                x: 0.1,
                y: 0.2,
                z: 0.3,
                w: 0.4,
            },
        };

        let converted = from_common(pose);
        assert_eq!(to_common(converted), pose);

        assert_eq!(
            converted.position,
            xr::Vector3f {
                x: 1.0,
                y: 2.0,
                z: 3.0
            }
        );
        assert_eq!(
            converted.orientation,
            xr::Quaternionf {
                x: 0.1,
                y: 0.2,
                z: 0.3,
                w: 0.4
            }
        );
    }

    #[test]
    fn combining_with_identity_changes_nothing() {
        let pose = facing_left_at(1.0, 2.0, 3.0);

        assert_close(combine(xr::Posef::IDENTITY, pose), pose);
        assert_close(combine(pose, xr::Posef::IDENTITY), pose);
    }

    #[test]
    fn positions_add_up_when_nothing_is_turned() {
        let combined = combine(at(1.0, 2.0, 3.0), at(0.5, 0.0, -1.0));

        assert_close(combined, at(1.5, 2.0, 2.0));
    }

    #[test]
    fn a_child_moves_in_the_direction_its_parent_faces() {
        let parent = facing_left_at(0.0, 1.0, 0.0);
        let one_metre_ahead = at(0.0, 0.0, -1.0);

        let combined = combine(parent, one_metre_ahead);

        assert_close(combined, facing_left_at(-1.0, 1.0, 0.0));
    }

    #[test]
    fn a_pose_combined_with_its_inverse_is_identity() {
        let pose = facing_left_at(1.0, 2.0, 3.0);

        assert_close(combine(inverse(pose), pose), xr::Posef::IDENTITY);
        assert_close(combine(pose, inverse(pose)), xr::Posef::IDENTITY);
    }
}
