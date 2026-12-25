//! A picture is rows of pixels from the top down. Each pixel is three bytes: red, green, blue.
//! Only the files that encode on the graphics card (card*.rs and h264_headers.rs) have unsafe code.

mod card;
mod card_encoder;
mod card_images;
mod decoder;
mod encoder;
mod h264_headers;
mod h264_numbers;
mod picture;
mod video_error;

pub use card_encoder::{CardEncoder, CardPicture};
pub use decoder::Decoder;
pub use encoder::{EncodedFrame, Encoder, EncoderSettings};
pub use picture::Picture;
pub use video_error::VideoError;
