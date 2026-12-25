use std::io;

#[derive(Debug)]
pub enum IpcError {
    ServerGone,
    TimedOut,
    BadAnswer,
    BadRequest,
    Io(io::Error),
}
