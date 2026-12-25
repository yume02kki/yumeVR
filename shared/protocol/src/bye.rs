use crate::BodyError;

pub const BYE_SIZE: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bye {
    pub reason: u8,
}

impl Bye {
    pub fn to_bytes(&self) -> [u8; BYE_SIZE] {
        [self.reason]
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Bye, BodyError> {
        if bytes.len() != BYE_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(Bye { reason: bytes[0] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bye_is_the_reason_in_one_byte() {
        let bye = Bye { reason: 3 };

        assert_eq!(bye.to_bytes(), [3]);
        assert_eq!(Bye::from_bytes(&[3]), Ok(bye));
    }

    #[test]
    fn a_body_of_the_wrong_length_is_refused() {
        assert_eq!(Bye::from_bytes(&[]), Err(BodyError::WrongLength));
        assert_eq!(Bye::from_bytes(&[1, 2]), Err(BodyError::WrongLength));
    }
}
