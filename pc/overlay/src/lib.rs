//! The menu that opens over a game when you press the menu button.
//! This crate decides what the menu shows, where it hangs in the room and what a controller
//! points at. It draws the menu as plain bytes. Putting it into the frame is the compositor's job.

mod canvas;
mod look;
mod matrix;
mod overlay;
mod page;
mod words;

pub use canvas::Canvas;
pub use matrix::Matrix;
pub use overlay::{Feel, Hands, Overlay, Quad, Tick};
pub use page::{Facts, PluginPage, Press};
