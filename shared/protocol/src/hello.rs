use crate::bytes::{read_f32, read_u16};
use crate::{BodyError, VideoFormat};

const FOV_SIZE: usize = 16;
const REFRESH_RATE_COUNT_AT: usize = 40;
const FIRST_REFRESH_RATE_AT: usize = 41;
const LONGEST_LIST: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fov {
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hello {
    pub eye_width: u16,
    pub eye_height: u16,
    pub left_eye_fov: Fov,
    pub right_eye_fov: Fov,
    pub eye_distance: f32,
    pub refresh_rates: Vec<u16>,
    pub video_formats: Vec<VideoFormat>,
}

impl Hello {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&self.eye_width.to_le_bytes());
        bytes.extend_from_slice(&self.eye_height.to_le_bytes());
        bytes.extend_from_slice(&fov_to_bytes(&self.left_eye_fov));
        bytes.extend_from_slice(&fov_to_bytes(&self.right_eye_fov));
        bytes.extend_from_slice(&self.eye_distance.to_le_bytes());
        add_refresh_rates(&mut bytes, &self.refresh_rates);
        add_video_formats(&mut bytes, &self.video_formats);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Hello, BodyError> {
        if bytes.len() < FIRST_REFRESH_RATE_AT {
            return Err(BodyError::WrongLength);
        }
        let refresh_rate_count = usize::from(bytes[REFRESH_RATE_COUNT_AT]);
        let format_count_at = FIRST_REFRESH_RATE_AT + refresh_rate_count * 2;
        if bytes.len() <= format_count_at {
            return Err(BodyError::WrongLength);
        }
        let format_count = usize::from(bytes[format_count_at]);
        let first_format_at = format_count_at + 1;
        if bytes.len() != first_format_at + format_count {
            return Err(BodyError::WrongLength);
        }
        Ok(Hello {
            eye_width: read_u16(bytes, 0),
            eye_height: read_u16(bytes, 2),
            left_eye_fov: read_fov(bytes, 4),
            right_eye_fov: read_fov(bytes, 4 + FOV_SIZE),
            eye_distance: read_f32(bytes, 36),
            refresh_rates: read_refresh_rates(&bytes[FIRST_REFRESH_RATE_AT..format_count_at]),
            video_formats: read_video_formats(&bytes[first_format_at..]),
        })
    }
}

fn fov_to_bytes(fov: &Fov) -> [u8; FOV_SIZE] {
    let mut bytes = [0; FOV_SIZE];
    bytes[0..4].copy_from_slice(&fov.left.to_le_bytes());
    bytes[4..8].copy_from_slice(&fov.right.to_le_bytes());
    bytes[8..12].copy_from_slice(&fov.up.to_le_bytes());
    bytes[12..16].copy_from_slice(&fov.down.to_le_bytes());
    bytes
}

fn read_fov(bytes: &[u8], start: usize) -> Fov {
    Fov {
        left: read_f32(bytes, start),
        right: read_f32(bytes, start + 4),
        up: read_f32(bytes, start + 8),
        down: read_f32(bytes, start + 12),
    }
}

fn add_refresh_rates(bytes: &mut Vec<u8>, refresh_rates: &[u16]) {
    let count = refresh_rates.len().min(LONGEST_LIST);
    bytes.push(count as u8);
    for refresh_rate in &refresh_rates[..count] {
        bytes.extend_from_slice(&refresh_rate.to_le_bytes());
    }
}

fn add_video_formats(bytes: &mut Vec<u8>, video_formats: &[VideoFormat]) {
    let count = video_formats.len().min(LONGEST_LIST);
    bytes.push(count as u8);
    for video_format in &video_formats[..count] {
        bytes.push(video_format.to_byte());
    }
}

fn read_refresh_rates(bytes: &[u8]) -> Vec<u16> {
    let mut refresh_rates = Vec::new();
    for start in (0..bytes.len()).step_by(2) {
        refresh_rates.push(read_u16(bytes, start));
    }
    refresh_rates
}

fn read_video_formats(bytes: &[u8]) -> Vec<VideoFormat> {
    let mut video_formats = Vec::new();
    for byte in bytes {
        if let Some(video_format) = VideoFormat::from_byte(*byte) {
            video_formats.push(video_format);
        }
    }
    video_formats
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Hello {
        Hello {
            eye_width: 1832,
            eye_height: 1920,
            left_eye_fov: Fov {
                left: -0.9,
                right: 0.8,
                up: 0.85,
                down: -0.95,
            },
            right_eye_fov: Fov {
                left: -0.8,
                right: 0.9,
                up: 0.85,
                down: -0.95,
            },
            eye_distance: 0.063,
            refresh_rates: vec![72, 90, 120],
            video_formats: vec![VideoFormat::H264],
        }
    }

    #[test]
    fn hello_round_trips() {
        let bytes = sample().to_bytes();

        assert_eq!(bytes.len(), 41 + 3 * 2 + 1 + 1);
        assert_eq!(Hello::from_bytes(&bytes), Ok(sample()));
    }

    #[test]
    fn empty_lists_round_trip() {
        let hello = Hello {
            refresh_rates: Vec::new(),
            video_formats: Vec::new(),
            ..sample()
        };
        let bytes = hello.to_bytes();

        assert_eq!(bytes.len(), 42);
        assert_eq!(Hello::from_bytes(&bytes), Ok(hello));
    }

    #[test]
    fn a_video_format_this_version_does_not_know_is_skipped() {
        let mut bytes = sample().to_bytes();
        bytes.pop();
        bytes.pop();
        bytes.extend_from_slice(&[2, 200, 1]);

        assert_eq!(Hello::from_bytes(&bytes), Ok(sample()));
    }

    #[test]
    fn every_cut_off_length_is_refused() {
        let bytes = sample().to_bytes();

        for length in 0..bytes.len() {
            assert_eq!(
                Hello::from_bytes(&bytes[..length]),
                Err(BodyError::WrongLength)
            );
        }
    }

    #[test]
    fn extra_bytes_at_the_end_are_refused() {
        let mut bytes = sample().to_bytes();
        bytes.push(0);

        assert_eq!(Hello::from_bytes(&bytes), Err(BodyError::WrongLength));
    }

    #[test]
    fn a_list_longer_than_one_byte_can_count_is_cut_at_255() {
        let hello = Hello {
            refresh_rates: vec![90; 300],
            ..sample()
        };
        let decoded = Hello::from_bytes(&hello.to_bytes()).unwrap();

        assert_eq!(decoded.refresh_rates.len(), 255);
    }
}
