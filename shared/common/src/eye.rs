#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eye {
    Left,
    Right,
}

/// How far apart the eyes are, in metres, until the HMD says how its lenses are set.
pub const EYE_DISTANCE: f32 = 0.063;
/// No HMD's lenses can be set outside these.
const NARROWEST_EYE_DISTANCE: f32 = 0.050;
const WIDEST_EYE_DISTANCE: f32 = 0.080;
const TENTHS_OF_A_MILLIMETRE_IN_A_METRE: f32 = 10_000.0;

/// The HMD tells its eye distance in tenths of a millimetre. This gives it in metres, or the
/// usual distance when the HMD told none or one that no HMD has.
pub fn eye_distance_from(tenths_of_a_millimetre: Option<u16>) -> f32 {
    let Some(tenths) = tenths_of_a_millimetre else {
        return EYE_DISTANCE;
    };
    let metres = tenths as f32 / TENTHS_OF_A_MILLIMETRE_IN_A_METRE;
    match (NARROWEST_EYE_DISTANCE..=WIDEST_EYE_DISTANCE).contains(&metres) {
        true => metres,
        false => EYE_DISTANCE,
    }
}

pub fn eye_distance_in_tenths_of_a_millimetre(metres: f32) -> u16 {
    (metres * TENTHS_OF_A_MILLIMETRE_IN_A_METRE).round() as u16
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_distance_the_hmd_tells_is_used() {
        assert!((eye_distance_from(Some(520)) - 0.052).abs() < 1e-6);
        assert_eq!(eye_distance_in_tenths_of_a_millimetre(0.052), 520);
    }

    #[test]
    fn without_one_or_with_one_no_hmd_has_the_usual_distance_is_used() {
        assert_eq!(eye_distance_from(None), EYE_DISTANCE);
        assert_eq!(eye_distance_from(Some(20)), EYE_DISTANCE);
        assert_eq!(eye_distance_from(Some(2000)), EYE_DISTANCE);
    }
}
