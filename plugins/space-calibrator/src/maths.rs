pub type Vector = [f64; 3];

pub fn plus(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn minus(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn length(a: Vector) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// A rotation, kept as a quaternion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Turn {
    pub const NONE: Turn = Turn {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// The turn that does `first` and then this one.
    pub fn after(self, first: Turn) -> Turn {
        let (a, b) = (self, first);
        Turn {
            x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        }
    }

    pub fn backwards(self) -> Turn {
        Turn {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    pub fn one_long(self) -> Turn {
        let long = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        Turn {
            x: self.x / long,
            y: self.y / long,
            z: self.z / long,
            w: self.w / long,
        }
    }

    /// The same turn as three rows of numbers: row `r` times a vector gives part `r` of the
    /// turned vector.
    pub fn rows(self) -> [Vector; 3] {
        let Turn { x, y, z, w } = self;
        [
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - z * w),
                2.0 * (x * z + y * w),
            ],
            [
                2.0 * (x * y + z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - x * w),
            ],
            [
                2.0 * (x * z - y * w),
                2.0 * (y * z + x * w),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ]
    }

    pub fn turn(self, vector: Vector) -> Vector {
        let rows = self.rows();
        let mut turned = [0.0; 3];
        for (part, row) in turned.iter_mut().zip(rows) {
            *part = row[0] * vector[0] + row[1] * vector[1] + row[2] * vector[2];
        }
        turned
    }

    /// The line this turn spins around. It is longer for a bigger turn, up to half a circle.
    pub fn axis(self) -> Vector {
        match self.w >= 0.0 {
            true => [self.x, self.y, self.z],
            false => [-self.x, -self.y, -self.z],
        }
    }
}

/// Where a device is and how it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub at: Vector,
    pub turn: Turn,
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUARTER_LEFT: Turn = Turn {
        x: 0.0,
        y: std::f64::consts::FRAC_1_SQRT_2,
        z: 0.0,
        w: std::f64::consts::FRAC_1_SQRT_2,
    };

    fn close(a: Vector, b: Vector) -> bool {
        length(minus(a, b)) < 1e-9
    }

    #[test]
    fn a_quarter_turn_to_the_left_points_forward_to_the_left() {
        assert!(close(QUARTER_LEFT.turn([0.0, 0.0, -1.0]), [-1.0, 0.0, 0.0]));
    }

    #[test]
    fn two_quarter_turns_make_a_half_turn() {
        let half = QUARTER_LEFT.after(QUARTER_LEFT);

        assert!(close(half.turn([1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]));
    }

    #[test]
    fn backwards_undoes_a_turn() {
        let there_and_back = QUARTER_LEFT.backwards().after(QUARTER_LEFT);

        assert!(close(there_and_back.turn([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]));
    }

    #[test]
    fn the_axis_of_a_turn_to_the_left_points_up() {
        let axis = QUARTER_LEFT.axis();

        assert!(axis[1] > 0.0 && axis[0] == 0.0 && axis[2] == 0.0);
    }
}
