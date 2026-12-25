use std::io;

#[derive(Debug)]
pub enum IpcError {
    ServerGone,
    TimedOut,
    BadAnswer,
    Io(io::Error),
}
