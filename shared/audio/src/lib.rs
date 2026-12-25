//! Sound is 48,000 samples a second, each a 16-bit number, cut into pieces of 10 ms. In stereo
//! the left and right samples take turns.

mod audio_error;
mod codec;
mod piece_clock;
mod playback;
mod tone;
mod wav;

pub use audio_error::AudioError;
pub use codec::{Channels, SAMPLE_RATE, SAMPLES_PER_PIECE, SoundDecoder, SoundEncoder};
pub use piece_clock::PieceClock;
pub use playback::Playback;
pub use tone::{loudness, pitch, tone_piece};
pub use wav::{Sound, read_wav, write_wav};
