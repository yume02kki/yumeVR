use crate::IpcError;
use crate::wire::{HEAD_POSE_ANSWER_SIZE, HEAD_POSE_REQUEST, read_head_pose_answer};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;
use yume_common::Pose;

pub const DEFAULT_ANSWER_WAIT: Duration = Duration::from_secs(1);

pub struct IpcClient {
    stream: UnixStream,
}

impl IpcClient {
    pub fn connect(socket_path: &Path, answer_wait: Duration) -> Result<IpcClient, IpcError> {
        let stream = match UnixStream::connect(socket_path) {
            Ok(stream) => stream,
            Err(error) => return Err(why_connecting_failed(error)),
        };
        stream
            .set_read_timeout(Some(answer_wait))
            .map_err(IpcError::Io)?;
        stream
            .set_write_timeout(Some(answer_wait))
            .map_err(IpcError::Io)?;
        Ok(IpcClient { stream })
    }

    pub fn head_pose(&mut self) -> Result<Option<Pose>, IpcError> {
        let sent = self.stream.write_all(&[HEAD_POSE_REQUEST]);
        sent.map_err(why_talking_failed)?;
        let mut answer = [0; HEAD_POSE_ANSWER_SIZE];
        let received = self.stream.read_exact(&mut answer);
        received.map_err(why_talking_failed)?;
        match read_head_pose_answer(&answer) {
            Some(head) => Ok(head),
            None => Err(IpcError::BadAnswer),
        }
    }
}

fn why_connecting_failed(error: io::Error) -> IpcError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => IpcError::ServerGone,
        _ => IpcError::Io(error),
    }
}

fn why_talking_failed(error: io::Error) -> IpcError {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => IpcError::TimedOut,
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionReset => IpcError::ServerGone,
        _ => IpcError::Io(error),
    }
}
