use crate::bytes::read_u16;
use crate::{BodyError, VideoFormat};

pub const CONFIG_SIZE: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub width: u16,
    pub height: u16,
    pub refresh_rate: u16,
    pub video_format: VideoFormat,
    pub pc_udp_port: u16,
}

impl Config {
    pub fn to_bytes(&self) -> [u8; CONFIG_SIZE] {
        let mut bytes = [0; CONFIG_SIZE];
        bytes[0..2].copy_from_slice(&self.width.to_le_bytes());
        bytes[2..4].copy_from_slice(&self.height.to_le_bytes());
        bytes[4..6].copy_from_slice(&self.refresh_rate.to_le_bytes());
        bytes[6] = self.video_format.to_byte();
        bytes[7..9].copy_from_slice(&self.pc_udp_port.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Config, BodyError> {
        if bytes.len() != CONFIG_SIZE {
            return Err(BodyError::WrongLength);
        }
        let Some(video_format) = VideoFormat::from_byte(bytes[6]) else {
            return Err(BodyError::UnknownVideoFormat(bytes[6]));
        };
        Ok(Config {
            width: read_u16(bytes, 0),
            height: read_u16(bytes, 2),
            refresh_rate: read_u16(bytes, 4),
            video_format,
            pc_udp_port: read_u16(bytes, 7),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Config = Config {
        width: 0x0201,
        height: 0x0403,
        refresh_rate: 90,
        video_format: VideoFormat::H264,
        pc_udp_port: 0x0605,
    };

    const SAMPLE_BYTES: [u8; CONFIG_SIZE] = [1, 2, 3, 4, 90, 0, 1, 5, 6];

    #[test]
    fn to_bytes_puts_every_field_where_the_protocol_says() {
        assert_eq!(SAMPLE.to_bytes(), SAMPLE_BYTES);
    }

    #[test]
    fn from_bytes_reads_every_field_back() {
        assert_eq!(Config::from_bytes(&SAMPLE_BYTES), Ok(SAMPLE));
    }

    #[test]
    fn a_body_of_the_wrong_length_is_refused() {
        assert_eq!(
            Config::from_bytes(&SAMPLE_BYTES[..8]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(Config::from_bytes(&[0; 10]), Err(BodyError::WrongLength));
    }

    #[test]
    fn an_unknown_video_format_is_refused() {
        let mut bytes = SAMPLE_BYTES;
        bytes[6] = 7;

        assert_eq!(
            Config::from_bytes(&bytes),
            Err(BodyError::UnknownVideoFormat(7))
        );
    }
}
