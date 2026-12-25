use crate::BodyError;
use crate::bytes::read_u32;
use crate::pose_bytes::{POSE_SIZE, pose_to_bytes, read_pose};
use yume_common::Pose;

const NUMBER_SIZE: usize = 4;
/// A number this far behind the newest one is not a late frame. The PC started counting again.
const A_NEW_COUNT_IS_THIS_FAR_BEHIND: u32 = 900;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoFrame {
    /// One more than the frame before it, so the HMD sees when a frame never came.
    pub number: u32,
    pub head_pose: Pose,
    pub h264: Vec<u8>,
}

impl VideoFrame {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&self.number.to_le_bytes());
        bytes.extend_from_slice(&pose_to_bytes(&self.head_pose));
        bytes.extend_from_slice(&self.h264);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<VideoFrame, BodyError> {
        if bytes.len() < NUMBER_SIZE + POSE_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(VideoFrame {
            number: read_u32(bytes, 0),
            head_pose: read_pose(bytes, NUMBER_SIZE),
            h264: bytes[NUMBER_SIZE + POSE_SIZE..].to_vec(),
        })
    }
}

/// What the number of a frame that just came says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// It is the next one to show. `frames_lost` frames before it never came.
    Next { frames_lost: u32 },
    /// A newer frame came before it, so it is of no use.
    TooLate,
}

/// Follows the numbers of the frames that come, on the HMD's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameNumbers {
    newest: Option<u32>,
}

impl FrameNumbers {
    pub fn take(&mut self, number: u32) -> Arrival {
        let Some(newest) = self.newest else {
            self.newest = Some(number);
            return Arrival::Next { frames_lost: 0 };
        };
        if number > newest {
            self.newest = Some(number);
            return Arrival::Next {
                frames_lost: number - newest - 1,
            };
        }
        if newest - number >= A_NEW_COUNT_IS_THIS_FAR_BEHIND {
            self.newest = Some(number);
            return Arrival::Next { frames_lost: 0 };
        }
        Arrival::TooLate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_comes_first_then_the_head_pose_and_the_video_is_the_rest() {
        let frame = VideoFrame {
            number: 7,
            head_pose: Pose::IDENTITY,
            h264: vec![1, 2, 3],
        };
        let bytes = frame.to_bytes();

        assert_eq!(bytes.len(), 35);
        assert_eq!(bytes[..4], [7, 0, 0, 0]);
        assert_eq!(bytes[32..], [1, 2, 3]);
        assert_eq!(VideoFrame::from_bytes(&bytes), Ok(frame));
    }

    #[test]
    fn a_body_too_short_for_the_number_and_the_head_pose_is_refused() {
        assert_eq!(
            VideoFrame::from_bytes(&[0; 31]),
            Err(BodyError::WrongLength)
        );
    }

    #[test]
    fn frames_in_a_row_lose_nothing() {
        let mut numbers = FrameNumbers::default();

        assert_eq!(numbers.take(40), Arrival::Next { frames_lost: 0 });
        assert_eq!(numbers.take(41), Arrival::Next { frames_lost: 0 });
    }

    #[test]
    fn a_jump_in_the_numbers_says_how_many_frames_never_came() {
        let mut numbers = FrameNumbers::default();
        numbers.take(40);

        assert_eq!(numbers.take(43), Arrival::Next { frames_lost: 2 });
    }

    #[test]
    fn a_frame_that_comes_after_a_newer_one_is_too_late() {
        let mut numbers = FrameNumbers::default();
        numbers.take(40);
        numbers.take(42);

        assert_eq!(numbers.take(41), Arrival::TooLate);
        assert_eq!(numbers.take(42), Arrival::TooLate);
    }

    #[test]
    fn a_pc_that_starts_again_counts_from_the_start_again() {
        let mut numbers = FrameNumbers::default();
        numbers.take(5000);

        assert_eq!(numbers.take(0), Arrival::Next { frames_lost: 0 });
        assert_eq!(numbers.take(1), Arrival::Next { frames_lost: 0 });
    }
}
