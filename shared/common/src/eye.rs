#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eye {
    Left,
    Right,
}

pub const EYE_DISTANCE: f32 = 0.063;
pub const HALF_FIELD_OF_VIEW: f32 = std::f32::consts::FRAC_PI_4;
