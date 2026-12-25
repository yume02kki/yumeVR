//! A picture is rows of pixels from the top down. Each pixel is three bytes: red, green, blue.

mod decoder;
mod encoder;
mod picture;
mod video_error;

pub use decoder::Decoder;
pub use encoder::{EncodedFrame, Encoder, EncoderSettings};
pub use picture::Picture;
pub use video_error::VideoError;
