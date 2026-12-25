//! The OpenXR library a game loads. Only entry.rs talks to the game, and only graphics.rs and
//! vulkan_setup.rs talk to Vulkan, so only those three files have unsafe code.

mod actions;
mod bindings;
mod entry;
mod frames;
mod graphics;
mod input;
mod log;
mod paths;
mod pose_math;
mod runtime;
mod spaces;
mod swapchains;
mod text;
mod trackers;
mod unsupported;
mod vulkan_setup;
