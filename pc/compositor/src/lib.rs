//! Merges the game's images into one frame and draws the menu over them. Only compositor.rs,
//! overlay_pass.rs and squeeze_pass.rs talk to Vulkan, so only they have unsafe code.

mod compositor;
mod layout;
mod overlay_pass;
mod squeeze_pass;

pub use compositor::{
    Compositor, CompositorError, SharedFrame, SourceImages, SourceView, SwapchainKey,
};
pub use overlay_pass::{DrawnOnTop, GameLayer, LayerBlend, OverlayQuad};
pub use squeeze_pass::{EyeSqueeze, NO_SQUEEZE};
