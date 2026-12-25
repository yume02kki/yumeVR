use crate::PacketLink;
use std::io;
use std::net::{SocketAddr, UdpSocket};

const RECEIVE_BUFFER_SIZE: usize = 2048;

pub struct UdpLink {
    socket: UdpSocket,
    peer: Option<SocketAddr>,
    follows_sender: bool,
}

impl UdpLink {
    pub fn listen(port: u16) -> io::Result<UdpLink> {
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        socket.set_nonblocking(true)?;
        Ok(UdpLink {
            socket,
            peer: None,
            follows_sender: true,
        })
    }

    pub fn connect(peer: SocketAddr) -> io::Result<UdpLink> {
        let socket = UdpSocket::bind(("0.0.0.0", 0))?;
        socket.set_nonblocking(true)?;
        Ok(UdpLink {
            socket,
            peer: Some(peer),
            follows_sender: false,
        })
    }

    pub fn local_port(&self) -> io::Result<u16> {
        Ok(self.socket.local_addr()?.port())
    }

    fn accepts_packets_from(&self, sender: SocketAddr) -> bool {
        self.follows_sender || self.peer == Some(sender)
    }
}

impl PacketLink for UdpLink {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        let Some(peer) = self.peer else {
            return Ok(());
        };
        self.socket.send_to(packet, peer)?;
        Ok(())
    }

    fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut buffer = [0; RECEIVE_BUFFER_SIZE];
        loop {
            let (length, sender) = match self.socket.recv_from(&mut buffer) {
                Ok(length_and_sender) => length_and_sender,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(error) => return Err(error),
            };
            if !self.accepts_packets_from(sender) {
                continue;
            }
            if self.follows_sender {
                self.peer = Some(sender);
            }
            return Ok(Some(buffer[..length].to_vec()));
        }
    }
}
