//! The OpenXR library a game loads. Only entry.rs talks to C, so only entry.rs has unsafe code.

mod actions;
mod entry;
mod frames;
mod log;
mod paths;
mod runtime;
mod text;
mod unsupported;
