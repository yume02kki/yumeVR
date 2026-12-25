//! Runs plugins: small programs that read where the devices are and say how to move them.
//! A plugin is its own process. yumeVR writes lines to it and reads lines from it, so a plugin
//! that crashes or hangs cannot take the server down. docs/plugins.md is the rule for the lines.

mod lines;
mod plugin;
mod plugins;
mod process;

pub use lines::{Device, Update};
pub use plugin::{Page, PluginState};
pub use plugins::{Changes, PluginStatus, Plugins};
