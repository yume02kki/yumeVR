use std::io;

pub trait PacketLink {
    fn send(&mut self, packet: &[u8]) -> io::Result<()>;
    fn receive(&mut self) -> io::Result<Option<Vec<u8>>>;
}
