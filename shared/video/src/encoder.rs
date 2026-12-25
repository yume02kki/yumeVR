use crate::{Picture, VideoError};
use openh264::OpenH264API;
use openh264::encoder::{BitRate, EncoderConfig, FrameRate, FrameType, IntraFramePeriod};
use openh264::formats::{RgbSliceU8, YUVBuffer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncoderSettings {
    pub bits_per_second: u32,
    pub frames_per_second: f32,
    pub frames_between_keyframes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedFrame {
    pub h264: Vec<u8>,
    pub is_keyframe: bool,
}

pub struct Encoder {
    codec: openh264::encoder::Encoder,
}

impl Encoder {
    pub fn new(settings: EncoderSettings) -> Result<Encoder, VideoError> {
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(settings.bits_per_second))
            .max_frame_rate(FrameRate::from_hz(settings.frames_per_second))
            .intra_frame_period(IntraFramePeriod::from_num_frames(
                settings.frames_between_keyframes,
            ))
            .skip_frames(false);
        match openh264::encoder::Encoder::with_api_config(OpenH264API::from_source(), config) {
            Ok(codec) => Ok(Encoder { codec }),
            Err(error) => Err(VideoError::Codec(error.to_string())),
        }
    }

    pub fn encode(&mut self, picture: &Picture) -> Result<EncodedFrame, VideoError> {
        let size = (picture.width(), picture.height());
        let yuv = YUVBuffer::from_rgb8_source(RgbSliceU8::new(picture.rgb(), size));
        match self.codec.encode(&yuv) {
            Ok(encoded) => Ok(EncodedFrame {
                h264: encoded.to_vec(),
                is_keyframe: encoded.frame_type() == FrameType::IDR,
            }),
            Err(error) => Err(VideoError::Codec(error.to_string())),
        }
    }

    pub fn request_keyframe(&mut self) {
        self.codec.force_intra_frame();
    }
}
