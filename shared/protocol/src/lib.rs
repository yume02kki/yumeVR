//! Numbers are little-endian. docs/protocol.md describes every byte.

mod assembler;
mod body_error;
mod bye;
mod bytes;
mod chunks;
mod config;
mod controller;
mod controller_input;
mod device_status;
mod header;
mod hello;
mod message;
mod message_type;
mod pairing_messages;
mod pong;
mod pose_bytes;
mod pose_message;
mod ready;
mod vibration;
mod video_format;
mod video_frame;
mod video_report;

pub use assembler::{Assembler, PacketError, Received};
pub use body_error::BodyError;
pub use bye::{BYE_SIZE, Bye};
pub use chunks::{MessageTooLong, split_into_packets};
pub use config::{CONFIG_SIZE, Config};
pub use controller::Controller;
pub use controller_input::CONTROLLER_INPUT_SIZE;
pub use device_status::{DeviceStatus, LONGEST_NAME};
pub use header::{HEADER_SIZE, Header, HeaderError, MAX_PAYLOAD_SIZE, PROTOCOL_VERSION};
pub use hello::{Fov, Hello};
pub use message::Message;
pub use message_type::MessageType;
pub use pairing_messages::{
    HMD_ID_SIZE, PROOF_SIZE, PairAnswer, PairResult, PairStart, RANDOM_SIZE, SPAKE_SIZE,
    SessionAnswer, SessionStart,
};
pub use pong::{PONG_SIZE, Pong};
pub use pose_bytes::POSE_SIZE;
pub use pose_message::PoseMessage;
pub use ready::{READY_SIZE, Ready};
pub use vibration::{VIBRATION_SIZE, Vibration};
pub use video_format::VideoFormat;
pub use video_frame::{Arrival, FrameNumbers, VideoFrame};
pub use video_report::VideoReport;
