//! A picture is rows of pixels from the top down. Each pixel is three bytes: red, green, blue.

mod card;
mod card_encoder;
mod decoder;
mod encoder;
mod h264_numbers;
mod picture;
mod video_error;

pub use card_encoder::{CardEncoder, CardPicture};
pub use decoder::Decoder;
pub use encoder::{EncodedFrame, Encoder, EncoderSettings};
pub use picture::Picture;
pub use video_error::VideoError;
