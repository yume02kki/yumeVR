//! The PC side. `RunningServer` connects the modules together; main.rs and yume-app both run it.

mod game_layers;
mod games;
mod order;
mod quality;
mod running;
mod server;
mod sound;
mod sound_devices;
mod status;
mod test_picture;
mod video_stream;

pub use quality::{Quality, QualityReason};
pub use running::{Report, RunningServer, Setup};
pub use server::PairingStatus;
pub use sound::SoundStatus;
pub use status::{Status, status_line};
pub use video_stream::VideoStatus;
pub use yume_plugins::{PluginState, PluginStatus};
pub use yume_protocol::DeviceStatus;
