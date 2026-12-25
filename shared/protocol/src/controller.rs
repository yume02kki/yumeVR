#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controller {
    Left = 1,
    Right = 2,
}

impl Controller {
    pub fn to_byte(self) -> u8 {
        self as u8
    }

    pub fn from_byte(byte: u8) -> Option<Controller> {
        match byte {
            1 => Some(Controller::Left),
            2 => Some(Controller::Right),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_is_one_and_right_is_two() {
        assert_eq!(Controller::Left.to_byte(), 1);
        assert_eq!(Controller::Right.to_byte(), 2);
    }

    #[test]
    fn both_controllers_round_trip() {
        assert_eq!(Controller::from_byte(1), Some(Controller::Left));
        assert_eq!(Controller::from_byte(2), Some(Controller::Right));
    }

    #[test]
    fn the_head_and_unknown_numbers_are_refused() {
        assert_eq!(Controller::from_byte(0), None);
        assert_eq!(Controller::from_byte(3), None);
    }
}
