use crate::BodyError;
use crate::pose_bytes::{POSE_SIZE, pose_to_bytes, read_pose};
use yume_common::Pose;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoFrame {
    pub head_pose: Pose,
    pub h264: Vec<u8>,
}

impl VideoFrame {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&pose_to_bytes(&self.head_pose));
        bytes.extend_from_slice(&self.h264);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<VideoFrame, BodyError> {
        if bytes.len() < POSE_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(VideoFrame {
            head_pose: read_pose(bytes, 0),
            h264: bytes[POSE_SIZE..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_pose_comes_first_and_the_video_is_the_rest() {
        let frame = VideoFrame {
            head_pose: Pose::IDENTITY,
            h264: vec![1, 2, 3],
        };
        let bytes = frame.to_bytes();

        assert_eq!(bytes.len(), 31);
        assert_eq!(bytes[28..], [1, 2, 3]);
        assert_eq!(VideoFrame::from_bytes(&bytes), Ok(frame));
    }

    #[test]
    fn a_body_too_short_for_the_head_pose_is_refused() {
        assert_eq!(
            VideoFrame::from_bytes(&[0; 27]),
            Err(BodyError::WrongLength)
        );
    }
}
