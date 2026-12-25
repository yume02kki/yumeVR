//! The wire to the PC. Until a PC answers, every packet goes to the whole network.
//!
//! A thread of its own takes packets off the network as they come. Android keeps only about a
//! hundred packets waiting, and a video frame is fifty, so reading once per picture loses frames.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use yume_net::{DEFAULT_UDP_PORT, PacketLink};

const RECEIVE_BUFFER_SIZE: usize = 2048;
/// After this long without a packet, the PC may have a new address.
const PC_IS_GONE_AFTER: Duration = Duration::from_secs(3);
/// The reading thread looks this often whether it should stop.
const LONGEST_WAIT_FOR_A_PACKET: Duration = Duration::from_millis(100);

type Packet = (Vec<u8>, SocketAddr);

pub struct PcLink {
    socket: UdpSocket,
    arrived: Receiver<Packet>,
    is_closed: Arc<AtomicBool>,
    /// Set when the PC's address was given in a file. Then nothing goes to the whole network.
    given_pc: Option<SocketAddr>,
    found_pc: Option<SocketAddr>,
    last_heard: Instant,
}

impl PcLink {
    pub fn open(given_pc: Option<SocketAddr>) -> io::Result<PcLink> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_read_timeout(Some(LONGEST_WAIT_FOR_A_PACKET))?;
        socket.set_broadcast(true)?;
        let (to_the_link, arrived) = channel();
        let is_closed = Arc::new(AtomicBool::new(false));
        let reading_socket = socket.try_clone()?;
        let reader_is_closed = is_closed.clone();
        std::thread::spawn(move || read_packets(reading_socket, to_the_link, reader_is_closed));
        Ok(PcLink {
            socket,
            arrived,
            is_closed,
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
        loop {
            let Ok((packet, sender)) = self.arrived.try_recv() else {
                return Ok(None);
            };
            if !self.is_the_pc(sender) {
                continue;
            }
            if self.found_pc.is_none() {
                println!("found the PC at {sender}");
                self.found_pc = Some(sender);
            }
            self.last_heard = Instant::now();
            return Ok(Some(packet));
        }
    }
}

impl Drop for PcLink {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Relaxed);
    }
}

fn read_packets(socket: UdpSocket, to_the_link: Sender<Packet>, is_closed: Arc<AtomicBool>) {
    let mut buffer = [0; RECEIVE_BUFFER_SIZE];
    while !is_closed.load(Ordering::Relaxed) {
        let Ok((length, sender)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        if to_the_link
            .send((buffer[..length].to_vec(), sender))
            .is_err()
        {
            return;
        }
    }
}
