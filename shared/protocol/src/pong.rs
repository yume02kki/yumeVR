use crate::BodyError;
use crate::bytes::read_u64;

pub const PONG_SIZE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pong {
    pub ping_sent_nanos: u64,
    pub ping_arrived_nanos: u64,
}

impl Pong {
    pub fn to_bytes(&self) -> [u8; PONG_SIZE] {
        let mut bytes = [0; PONG_SIZE];
        bytes[0..8].copy_from_slice(&self.ping_sent_nanos.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.ping_arrived_nanos.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Pong, BodyError> {
        if bytes.len() != PONG_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(Pong {
            ping_sent_nanos: read_u64(bytes, 0),
            ping_arrived_nanos: read_u64(bytes, 8),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Pong = Pong {
        ping_sent_nanos: 0x0807_0605_0403_0201,
        ping_arrived_nanos: 0x100F_0E0D_0C0B_0A09,
    };

    const SAMPLE_BYTES: [u8; PONG_SIZE] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

    #[test]
    fn to_bytes_puts_both_times_where_the_protocol_says() {
        assert_eq!(SAMPLE.to_bytes(), SAMPLE_BYTES);
    }

    #[test]
    fn from_bytes_reads_both_times_back() {
        assert_eq!(Pong::from_bytes(&SAMPLE_BYTES), Ok(SAMPLE));
    }

    #[test]
    fn a_body_of_the_wrong_length_is_refused() {
        assert_eq!(Pong::from_bytes(&[]), Err(BodyError::WrongLength));
        assert_eq!(
            Pong::from_bytes(&SAMPLE_BYTES[..15]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(Pong::from_bytes(&[0; 17]), Err(BodyError::WrongLength));
    }
}
