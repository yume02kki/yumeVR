use crate::BodyError;
use crate::bytes::read_u16;

pub const READY_SIZE: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ready {
    pub hmd_udp_port: u16,
}

impl Ready {
    pub fn to_bytes(&self) -> [u8; READY_SIZE] {
        self.hmd_udp_port.to_le_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Ready, BodyError> {
        if bytes.len() != READY_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(Ready {
            hmd_udp_port: read_u16(bytes, 0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_is_the_port_in_two_bytes() {
        let ready = Ready {
            hmd_udp_port: 0x0201,
        };

        assert_eq!(ready.to_bytes(), [1, 2]);
        assert_eq!(Ready::from_bytes(&[1, 2]), Ok(ready));
    }

    #[test]
    fn a_body_of_the_wrong_length_is_refused() {
        assert_eq!(Ready::from_bytes(&[1]), Err(BodyError::WrongLength));
        assert_eq!(Ready::from_bytes(&[1, 2, 3]), Err(BodyError::WrongLength));
    }
}
