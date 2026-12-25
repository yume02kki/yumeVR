use crate::MessageType;
use crate::bytes::{read_u16, read_u32, read_u64};

pub const PROTOCOL_VERSION: u8 = 1;
pub const HEADER_SIZE: usize = 20;
pub const MAX_PAYLOAD_SIZE: usize = 1380;

const SEALED_BIT: u8 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub counter: u32,
    pub message_type: MessageType,
    pub sealed: bool,
    pub timestamp_nanos: u64,
    pub chunk_index: u16,
    pub total_chunks: u16,
    pub payload_length: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderError {
    TooShort,
    WrongVersion(u8),
    UnknownMessageType(u8),
    BadChunkIndex,
    PayloadTooLong,
}

impl Header {
    pub fn to_bytes(&self) -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[0] = PROTOCOL_VERSION;
        bytes[1..5].copy_from_slice(&self.counter.to_le_bytes());
        bytes[5] = self.message_type.to_byte();
        if self.sealed {
            bytes[5] |= SEALED_BIT;
        }
        bytes[6..14].copy_from_slice(&self.timestamp_nanos.to_le_bytes());
        bytes[14..16].copy_from_slice(&self.chunk_index.to_le_bytes());
        bytes[16..18].copy_from_slice(&self.total_chunks.to_le_bytes());
        bytes[18..20].copy_from_slice(&self.payload_length.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Header, HeaderError> {
        if bytes.len() < HEADER_SIZE {
            return Err(HeaderError::TooShort);
        }
        if bytes[0] != PROTOCOL_VERSION {
            return Err(HeaderError::WrongVersion(bytes[0]));
        }
        let Some(message_type) = MessageType::from_byte(bytes[5] & !SEALED_BIT) else {
            return Err(HeaderError::UnknownMessageType(bytes[5]));
        };
        let header = Header {
            counter: read_u32(bytes, 1),
            message_type,
            sealed: bytes[5] & SEALED_BIT != 0,
            timestamp_nanos: read_u64(bytes, 6),
            chunk_index: read_u16(bytes, 14),
            total_chunks: read_u16(bytes, 16),
            payload_length: read_u16(bytes, 18),
        };
        header.check()?;
        Ok(header)
    }

    fn check(&self) -> Result<(), HeaderError> {
        if self.chunk_index == 0 || self.chunk_index > self.total_chunks {
            return Err(HeaderError::BadChunkIndex);
        }
        if usize::from(self.payload_length) > MAX_PAYLOAD_SIZE {
            return Err(HeaderError::PayloadTooLong);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Header = Header {
        counter: 0x0403_0201,
        message_type: MessageType::Pose,
        sealed: false,
        timestamp_nanos: 0x0807_0605_0403_0201,
        chunk_index: 2,
        total_chunks: 3,
        payload_length: 128,
    };

    const SAMPLE_BYTES: [u8; HEADER_SIZE] =
        [1, 1, 2, 3, 4, 7, 1, 2, 3, 4, 5, 6, 7, 8, 2, 0, 3, 0, 128, 0];

    #[test]
    fn to_bytes_puts_every_field_where_the_protocol_says() {
        assert_eq!(SAMPLE.to_bytes(), SAMPLE_BYTES);
    }

    #[test]
    fn from_bytes_reads_every_field_back() {
        assert_eq!(Header::from_bytes(&SAMPLE_BYTES), Ok(SAMPLE));
    }

    #[test]
    fn from_bytes_ignores_the_body_after_the_header() {
        let mut packet = SAMPLE_BYTES.to_vec();
        packet.extend_from_slice(&[9, 9, 9]);

        assert_eq!(Header::from_bytes(&packet), Ok(SAMPLE));
    }

    #[test]
    fn cut_off_bytes_are_refused() {
        assert_eq!(Header::from_bytes(&[]), Err(HeaderError::TooShort));
        assert_eq!(
            Header::from_bytes(&SAMPLE_BYTES[..19]),
            Err(HeaderError::TooShort)
        );
    }

    #[test]
    fn another_version_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[0] = 2;

        assert_eq!(
            Header::from_bytes(&bytes),
            Err(HeaderError::WrongVersion(2))
        );
    }

    #[test]
    fn an_unknown_message_type_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[5] = 99;

        assert_eq!(
            Header::from_bytes(&bytes),
            Err(HeaderError::UnknownMessageType(99))
        );
    }

    #[test]
    fn chunk_index_zero_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[14] = 0;

        assert_eq!(Header::from_bytes(&bytes), Err(HeaderError::BadChunkIndex));
    }

    #[test]
    fn a_chunk_index_past_the_total_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[14] = 4;

        assert_eq!(Header::from_bytes(&bytes), Err(HeaderError::BadChunkIndex));
    }

    #[test]
    fn a_payload_longer_than_a_packet_allows_is_refused() {
        let too_long = Header {
            payload_length: 1381,
            ..SAMPLE
        };

        assert_eq!(
            Header::from_bytes(&too_long.to_bytes()),
            Err(HeaderError::PayloadTooLong)
        );
    }

    #[test]
    fn the_longest_allowed_payload_is_accepted() {
        let longest = Header {
            payload_length: 1380,
            ..SAMPLE
        };

        assert_eq!(Header::from_bytes(&longest.to_bytes()), Ok(longest));
    }

    #[test]
    fn a_sealed_message_sets_the_top_bit_of_the_type() {
        let sealed = Header {
            sealed: true,
            ..SAMPLE
        };

        let bytes = sealed.to_bytes();

        assert_eq!(bytes[5], 128 + MessageType::Pose.to_byte());
        assert_eq!(Header::from_bytes(&bytes), Ok(sealed));
    }
}
