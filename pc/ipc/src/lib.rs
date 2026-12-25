//! The server listens on a Unix socket. A game's runtime connects, asks where the head and hands are and
//! tells the server about its swapchains and finished frames.

mod client;
mod game;
mod ipc_error;
mod server;
mod socket_path;
mod wire;

pub use client::{DEFAULT_ANSWER_WAIT, IpcClient};
pub use game::{
    Buzz, FrameLayer, FrameView, GameEvent, GameFrame, Hand, LayerAlpha, LayerPlace,
    MOST_EXTRA_LAYERS, MOST_IMAGES_IN_A_SWAPCHAIN, MOST_VIEWS_IN_A_FRAME, SeenBy, Side,
    SwapchainInfo, Tracking,
};
pub use ipc_error::IpcError;
pub use server::IpcServer;
pub use socket_path::default_socket_path;
