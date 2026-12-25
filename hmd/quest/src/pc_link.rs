//! The wire to the PC. Until a PC answers, every packet goes to the whole network.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};
use yume_net::{DEFAULT_UDP_PORT, PacketLink};

const RECEIVE_BUFFER_SIZE: usize = 2048;
/// After this long without a packet, the PC may have a new address.
const PC_IS_GONE_AFTER: Duration = Duration::from_secs(3);

pub struct PcLink {
    socket: UdpSocket,
    /// Set when the PC's address was given in a file. Then nothing goes to the whole network.
    given_pc: Option<SocketAddr>,
    found_pc: Option<SocketAddr>,
    last_heard: Instant,
}

impl PcLink {
    pub fn open(given_pc: Option<SocketAddr>) -> io::Result<PcLink> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        Ok(PcLink {
            socket,
            given_pc,
            found_pc: None,
            last_heard: Instant::now(),
        })
    }

    fn where_to_send(&self) -> SocketAddr {
        let everyone = SocketAddr::from((Ipv4Addr::BROADCAST, DEFAULT_UDP_PORT));
        self.found_pc.or(self.given_pc).unwrap_or(everyone)
    }

    fn forget_a_pc_that_is_gone(&mut self) {
        if self.found_pc.is_some() && self.last_heard.elapsed() > PC_IS_GONE_AFTER {
            println!("the PC went quiet, looking for it again");
            self.found_pc = None;
        }
    }

    fn is_the_pc(&self, sender: SocketAddr) -> bool {
        match self.found_pc.or(self.given_pc) {
            Some(pc) => pc == sender,
            None => true,
        }
    }
}

impl PacketLink for PcLink {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        self.forget_a_pc_that_is_gone();
        self.socket.send_to(packet, self.where_to_send())?;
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
            if !self.is_the_pc(sender) {
                continue;
            }
            if self.found_pc.is_none() {
                println!("found the PC at {sender}");
                self.found_pc = Some(sender);
            }
            self.last_heard = Instant::now();
            return Ok(Some(buffer[..length].to_vec()));
        }
    }
}
