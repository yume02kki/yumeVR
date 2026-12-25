//! Pairs an HMD with a PC by a PIN, and seals the messages between them. docs/protocol.md has the steps.

mod hmd_side;
mod key_store;
mod keys;
mod pc_side;
mod pin;
mod random;
mod session;
mod spake;

pub use hmd_side::{HmdAnswer, HmdSide, WRONG_TRIES_FOR_A_NEW_PIN};
pub use key_store::{StoredKey, config_file, read_keys, write_keys};
pub use keys::{KEY_SIZE, PairKey};
pub use pc_side::{PcAnswer, PcSide};
pub use pin::Pin;
pub use random::random_bytes;
pub use session::{Session, Side};

pub const RESEND_NANOS: u64 = 500_000_000;
