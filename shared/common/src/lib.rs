//! Positions are in metres and rotations are quaternions.
//! Directions match OpenXR: x is right, y is up and -z is forward.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Position,
    pub rotation: Rotation,
}

impl Pose {
    pub const IDENTITY: Pose = Pose {
        position: Position {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: Rotation {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        },
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_at_the_origin_and_not_turned() {
        let pose = Pose::IDENTITY;

        assert_eq!(
            pose.position,
            Position {
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
        );
        assert_eq!(
            pose.rotation,
            Rotation {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                w: 1.0
            }
        );
    }
}
