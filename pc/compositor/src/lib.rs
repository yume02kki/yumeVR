//! Merges the game's images into one frame. Only compositor.rs talks to Vulkan, so only it has
//! unsafe code.

mod compositor;
mod layout;

pub use compositor::{
    Compositor, CompositorError, SharedFrame, SourceImages, SourceView, SwapchainKey,
};
