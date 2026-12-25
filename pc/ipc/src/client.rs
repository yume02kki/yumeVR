use crate::IpcError;
use crate::game::{GameFrame, MOST_IMAGES_IN_A_SWAPCHAIN, SwapchainInfo};
use crate::wire::{HEAD_POSE_ANSWER_SIZE, Request, read_head_pose_answer, write_request};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::io::{self, IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::BorrowedFd;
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
        self.send(&Request::HeadPose, &[])?;
        let mut answer = [0; HEAD_POSE_ANSWER_SIZE];
        let received = self.stream.read_exact(&mut answer);
        received.map_err(why_talking_failed)?;
        match read_head_pose_answer(&answer) {
            Some(head) => Ok(head),
            None => Err(IpcError::BadAnswer),
        }
    }

    pub fn share_swapchain(
        &mut self,
        info: SwapchainInfo,
        images: &[BorrowedFd],
    ) -> Result<(), IpcError> {
        let request = Request::SwapchainCreated {
            info,
            image_count: images.len(),
        };
        self.send(&request, images)
    }

    pub fn forget_swapchain(&mut self, handle: u64) -> Result<(), IpcError> {
        self.send(&Request::SwapchainDestroyed { handle }, &[])
    }

    pub fn end_frame(&mut self, frame: GameFrame) -> Result<(), IpcError> {
        self.send(&Request::FrameEnded(frame), &[])
    }

    fn send(&mut self, request: &Request, images: &[BorrowedFd]) -> Result<(), IpcError> {
        let Some(bytes) = write_request(request) else {
            return Err(IpcError::BadRequest);
        };
        if images.is_empty() {
            let sent = self.stream.write_all(&bytes);
            return sent.map_err(why_talking_failed);
        }
        let mut space =
            [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_IMAGES_IN_A_SWAPCHAIN))];
        let mut attached = SendAncillaryBuffer::new(&mut space);
        if !attached.push(SendAncillaryMessage::ScmRights(images)) {
            return Err(IpcError::BadRequest);
        }
        let data = [IoSlice::new(&bytes)];
        match sendmsg(&self.stream, &data, &mut attached, SendFlags::empty()) {
            Ok(count) if count == bytes.len() => Ok(()),
            Ok(_) => Err(IpcError::Io(io::ErrorKind::WriteZero.into())),
            Err(error) => Err(why_talking_failed(error.into())),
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
