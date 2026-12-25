//! The OpenXR library a game loads. Only entry.rs talks to C, so only entry.rs has unsafe code.

mod entry;
mod log;
mod runtime;
mod text;
mod unsupported;
