//! The server listens on a Unix socket. A game's runtime connects, asks and waits for the answer.

mod client;
mod ipc_error;
mod server;
mod socket_path;
mod wire;

pub use client::{DEFAULT_ANSWER_WAIT, IpcClient};
pub use ipc_error::IpcError;
pub use server::IpcServer;
pub use socket_path::default_socket_path;
