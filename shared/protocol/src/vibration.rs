use crate::bytes::{read_f32, read_u16};
use crate::{BodyError, Controller};

pub const VIBRATION_SIZE: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vibration {
    pub controller: Controller,
    pub strength: f32,
    pub length_millis: u16,
}

impl Vibration {
    pub fn to_bytes(&self) -> [u8; VIBRATION_SIZE] {
        let mut bytes = [0; VIBRATION_SIZE];
        bytes[0] = self.controller.to_byte();
        bytes[1..5].copy_from_slice(&self.strength.to_le_bytes());
        bytes[5..7].copy_from_slice(&self.length_millis.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Vibration, BodyError> {
        if bytes.len() != VIBRATION_SIZE {
            return Err(BodyError::WrongLength);
        }
        let Some(controller) = Controller::from_byte(bytes[0]) else {
            return Err(BodyError::UnknownController(bytes[0]));
        };
        let strength = read_f32(bytes, 1);
        if !(0.0..=1.0).contains(&strength) {
            return Err(BodyError::StrengthOutOfRange);
        }
        Ok(Vibration {
            controller,
            strength,
            length_millis: read_u16(bytes, 5),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Vibration = Vibration {
        controller: Controller::Right,
        strength: 0.5,
        length_millis: 300,
    };

    const SAMPLE_BYTES: [u8; VIBRATION_SIZE] = [2, 0, 0, 0, 63, 44, 1];

    fn bytes_with_strength(strength: f32) -> [u8; VIBRATION_SIZE] {
        let vibration = Vibration { strength, ..SAMPLE };
        vibration.to_bytes()
    }

    #[test]
    fn to_bytes_puts_every_field_where_the_protocol_says() {
        assert_eq!(SAMPLE.to_bytes(), SAMPLE_BYTES);
    }

    #[test]
    fn from_bytes_reads_every_field_back() {
        assert_eq!(Vibration::from_bytes(&SAMPLE_BYTES), Ok(SAMPLE));
    }

    #[test]
    fn a_body_of_the_wrong_length_is_refused() {
        assert_eq!(Vibration::from_bytes(&[]), Err(BodyError::WrongLength));
        assert_eq!(
            Vibration::from_bytes(&SAMPLE_BYTES[..6]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(Vibration::from_bytes(&[0; 8]), Err(BodyError::WrongLength));
    }

    #[test]
    fn an_unknown_controller_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[0] = 0;

        assert_eq!(
            Vibration::from_bytes(&bytes),
            Err(BodyError::UnknownController(0))
        );
    }

    #[test]
    fn strength_zero_and_one_are_accepted() {
        assert!(Vibration::from_bytes(&bytes_with_strength(0.0)).is_ok());
        assert!(Vibration::from_bytes(&bytes_with_strength(1.0)).is_ok());
    }

    #[test]
    fn strength_outside_zero_to_one_is_refused() {
        for strength in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert_eq!(
                Vibration::from_bytes(&bytes_with_strength(strength)),
                Err(BodyError::StrengthOutOfRange)
            );
        }
    }
}
