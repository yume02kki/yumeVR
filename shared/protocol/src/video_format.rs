#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoFormat {
    H264 = 1,
}

impl VideoFormat {
    pub fn to_byte(self) -> u8 {
        self as u8
    }

    pub fn from_byte(byte: u8) -> Option<VideoFormat> {
        match byte {
            1 => Some(VideoFormat::H264),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_is_number_one() {
        assert_eq!(VideoFormat::H264.to_byte(), 1);
        assert_eq!(VideoFormat::from_byte(1), Some(VideoFormat::H264));
    }

    #[test]
    fn other_numbers_are_refused() {
        assert_eq!(VideoFormat::from_byte(0), None);
        assert_eq!(VideoFormat::from_byte(2), None);
    }
}
