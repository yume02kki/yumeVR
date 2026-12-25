use crate::{Pose, Position, Rotation};

impl Position {
    pub fn plus(self, other: Position) -> Position {
        Position {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }

    pub fn minus(self, other: Position) -> Position {
        Position {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }

    pub fn times(self, factor: f32) -> Position {
        Position {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }

    pub fn dot(self, other: Position) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }
}

impl Rotation {
    pub const NONE: Rotation = Rotation {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub fn to_the_left(angle: f32) -> Rotation {
        Rotation {
            x: 0.0,
            y: (angle / 2.0).sin(),
            z: 0.0,
            w: (angle / 2.0).cos(),
        }
    }

    pub fn turn_to_the_left(self) -> f32 {
        let Rotation { x, y, z, w } = self;
        let sideways = 2.0 * (x * z + w * y);
        let forwards = 1.0 - 2.0 * (x * x + y * y);
        sideways.atan2(forwards)
    }

    pub fn after(self, first: Rotation) -> Rotation {
        let (a, b) = (self, first);
        Rotation {
            x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        }
    }

    pub fn backwards(self) -> Rotation {
        Rotation {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    pub fn turn(self, point: Position) -> Position {
        let axis = Position {
            x: self.x,
            y: self.y,
            z: self.z,
        };
        let once = cross(axis, point).plus(point.times(self.w));
        point.plus(cross(axis, once).times(2.0))
    }
}

fn cross(a: Position, b: Position) -> Position {
    Position {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

impl Pose {
    pub fn place(self, point: Position) -> Position {
        self.rotation.turn(point).plus(self.position)
    }

    pub fn moved_by(self, change: Pose) -> Pose {
        Pose {
            position: change.place(self.position),
            rotation: change.rotation.after(self.rotation),
        }
    }

    pub fn backwards(self) -> Pose {
        let rotation = self.rotation.backwards();
        Pose {
            position: rotation.turn(self.position).times(-1.0),
            rotation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn at(x: f32, y: f32, z: f32) -> Position {
        Position { x, y, z }
    }

    fn assert_close(found: Position, wanted: Position) {
        let apart = found.minus(wanted);
        assert!(apart.dot(apart) < 1e-10, "{found:?} is not {wanted:?}");
    }

    #[test]
    fn a_quarter_turn_to_the_left_points_forward_to_the_left() {
        let turned = Rotation::to_the_left(FRAC_PI_2).turn(at(0.0, 0.0, -1.0));

        assert_close(turned, at(-1.0, 0.0, 0.0));
    }

    #[test]
    fn the_turn_to_the_left_is_read_back() {
        let angle = Rotation::to_the_left(0.7).turn_to_the_left();

        assert!((angle - 0.7).abs() < 1e-6);
    }

    #[test]
    fn two_turns_add_up() {
        let both = Rotation::to_the_left(0.5).after(Rotation::to_the_left(0.25));

        assert!((both.turn_to_the_left() - 0.75).abs() < 1e-6);
    }

    #[test]
    fn a_pose_places_a_point_by_turning_then_moving() {
        let pose = Pose {
            position: at(1.0, 2.0, 3.0),
            rotation: Rotation::to_the_left(FRAC_PI_2),
        };

        assert_close(pose.place(at(0.0, 0.0, -1.0)), at(0.0, 2.0, 3.0));
    }

    #[test]
    fn a_change_and_its_backwards_cancel_out() {
        let change = Pose {
            position: at(0.4, -0.1, 2.0),
            rotation: Rotation::to_the_left(1.1),
        };
        let start = Pose {
            position: at(1.0, 1.6, -0.5),
            rotation: Rotation::to_the_left(-0.3),
        };

        let back = start.moved_by(change).moved_by(change.backwards());

        assert_close(back.position, start.position);
        assert!((back.rotation.turn_to_the_left() + 0.3).abs() < 1e-5);
    }
}
