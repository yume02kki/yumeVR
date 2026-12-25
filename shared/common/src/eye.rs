#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eye {
    Left,
    Right,
}

pub const EYE_DISTANCE: f32 = 0.063;

/// How far an eye sees to each side, in radians from straight ahead. Left and down are negative.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldOfView {
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
}

/// What a Quest 3 reports for its eyes: 54 degrees outwards, 40 inwards, 44 up and 55 down.
const OUTWARDS: f32 = 0.9425;
const INWARDS: f32 = 0.6981;
const UP: f32 = 0.7679;
const DOWN: f32 = 0.9599;

pub fn field_of_view(eye: Eye) -> FieldOfView {
    let (left, right) = match eye {
        Eye::Left => (-OUTWARDS, INWARDS),
        Eye::Right => (-INWARDS, OUTWARDS),
    };
    FieldOfView {
        left,
        right,
        up: UP,
        down: -DOWN,
    }
}
