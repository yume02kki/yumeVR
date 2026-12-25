use crate::{Picture, VideoError};
use openh264::formats::YUVSource;

pub struct Decoder {
    codec: openh264::decoder::Decoder,
}

impl Decoder {
    pub fn new() -> Result<Decoder, VideoError> {
        match openh264::decoder::Decoder::new() {
            Ok(codec) => Ok(Decoder { codec }),
            Err(error) => Err(VideoError::Codec(error.to_string())),
        }
    }

    pub fn decode(&mut self, h264: &[u8]) -> Result<Option<Picture>, VideoError> {
        let decoded = match self.codec.decode(h264) {
            Ok(Some(decoded)) => decoded,
            Ok(None) => return Ok(None),
            Err(error) => return Err(VideoError::Codec(error.to_string())),
        };
        let (width, height) = decoded.dimensions();
        let mut rgb = vec![0; width * height * 3];
        decoded.write_rgb8(&mut rgb);
        let picture = Picture::new(width, height, rgb)?;
        Ok(Some(picture))
    }
}
