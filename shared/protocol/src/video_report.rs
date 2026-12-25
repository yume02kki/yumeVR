use crate::BodyError;
use crate::bytes::read_u16;

const SIZE: usize = 5;
const WANTS_A_WHOLE_PICTURE: u8 = 1;

/// What happened to the video since the HMD's last report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoReport {
    pub frames_received: u16,
    pub frames_lost: u16,
    pub wants_a_whole_picture: bool,
}

impl VideoReport {
    pub fn to_bytes(&self) -> [u8; SIZE] {
        let received = self.frames_received.to_le_bytes();
        let lost = self.frames_lost.to_le_bytes();
        let flags = match self.wants_a_whole_picture {
            true => WANTS_A_WHOLE_PICTURE,
            false => 0,
        };
        [received[0], received[1], lost[0], lost[1], flags]
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<VideoReport, BodyError> {
        if bytes.len() != SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(VideoReport {
            frames_received: read_u16(bytes, 0),
            frames_lost: read_u16(bytes, 2),
            wants_a_whole_picture: bytes[4] & WANTS_A_WHOLE_PICTURE != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_survives_the_trip() {
        let report = VideoReport {
            frames_received: 18,
            frames_lost: 300,
            wants_a_whole_picture: true,
        };

        assert_eq!(VideoReport::from_bytes(&report.to_bytes()), Ok(report));
    }

    #[test]
    fn the_bytes_are_in_the_documented_order() {
        let report = VideoReport {
            frames_received: 0x0102,
            frames_lost: 0x0304,
            wants_a_whole_picture: true,
        };

        assert_eq!(report.to_bytes(), [0x02, 0x01, 0x04, 0x03, 1]);
    }

    #[test]
    fn a_report_of_the_wrong_length_is_refused() {
        assert_eq!(
            VideoReport::from_bytes(&[0; 4]),
            Err(BodyError::WrongLength)
        );
    }
}
