use crate::PacketLink;
use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};

struct Wires {
    to_first: VecDeque<Vec<u8>>,
    to_second: VecDeque<Vec<u8>>,
    unplugged: bool,
    packets_to_lose: usize,
    lose_one_in: Option<usize>,
    packets_sent: usize,
}

pub struct FakeNetwork {
    wires: Arc<Mutex<Wires>>,
}

pub struct FakeLink {
    wires: Arc<Mutex<Wires>>,
    is_first: bool,
}

impl FakeNetwork {
    pub fn new() -> FakeNetwork {
        let wires = Wires {
            to_first: VecDeque::new(),
            to_second: VecDeque::new(),
            unplugged: false,
            packets_to_lose: 0,
            lose_one_in: None,
            packets_sent: 0,
        };
        FakeNetwork {
            wires: Arc::new(Mutex::new(wires)),
        }
    }

    pub fn links(&self) -> (FakeLink, FakeLink) {
        let first = FakeLink {
            wires: Arc::clone(&self.wires),
            is_first: true,
        };
        let second = FakeLink {
            wires: Arc::clone(&self.wires),
            is_first: false,
        };
        (first, second)
    }

    pub fn set_unplugged(&self, unplugged: bool) {
        self.wires.lock().unwrap().unplugged = unplugged;
    }

    pub fn lose_next_packets(&self, count: usize) {
        self.wires.lock().unwrap().packets_to_lose = count;
    }

    pub fn lose_one_packet_in(&self, every: usize) {
        self.wires.lock().unwrap().lose_one_in = Some(every);
    }
}

impl Default for FakeNetwork {
    fn default() -> FakeNetwork {
        FakeNetwork::new()
    }
}

impl PacketLink for FakeLink {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        let mut wires = self.wires.lock().unwrap();
        if wires.unplugged {
            return Ok(());
        }
        if wires.packets_to_lose > 0 {
            wires.packets_to_lose -= 1;
            return Ok(());
        }
        wires.packets_sent += 1;
        if let Some(every) = wires.lose_one_in
            && wires.packets_sent.is_multiple_of(every)
        {
            return Ok(());
        }
        if self.is_first {
            wires.to_second.push_back(packet.to_vec());
        } else {
            wires.to_first.push_back(packet.to_vec());
        }
        Ok(())
    }

    fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut wires = self.wires.lock().unwrap();
        if self.is_first {
            Ok(wires.to_first.pop_front())
        } else {
            Ok(wires.to_second.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_one_side_sends_the_other_receives_in_order() {
        let (mut first, mut second) = FakeNetwork::new().links();

        first.send(&[1]).unwrap();
        first.send(&[2]).unwrap();

        assert_eq!(second.receive().unwrap(), Some(vec![1]));
        assert_eq!(second.receive().unwrap(), Some(vec![2]));
        assert_eq!(second.receive().unwrap(), None);
        assert_eq!(first.receive().unwrap(), None);
    }

    #[test]
    fn it_works_in_both_directions() {
        let (mut first, mut second) = FakeNetwork::new().links();

        second.send(&[3]).unwrap();

        assert_eq!(first.receive().unwrap(), Some(vec![3]));
    }

    #[test]
    fn an_unplugged_network_loses_everything_until_plugged_back_in() {
        let network = FakeNetwork::new();
        let (mut first, mut second) = network.links();

        network.set_unplugged(true);
        first.send(&[1]).unwrap();
        network.set_unplugged(false);
        first.send(&[2]).unwrap();

        assert_eq!(second.receive().unwrap(), Some(vec![2]));
        assert_eq!(second.receive().unwrap(), None);
    }

    #[test]
    fn it_can_lose_one_packet_in_every_so_many() {
        let network = FakeNetwork::new();
        let (mut first, mut second) = network.links();

        network.lose_one_packet_in(50);
        for _ in 0..1000 {
            first.send(&[1]).unwrap();
        }
        let mut arrived = 0;
        while second.receive().unwrap().is_some() {
            arrived += 1;
        }

        assert_eq!(arrived, 980);
    }

    #[test]
    fn it_can_lose_just_the_next_few_packets() {
        let network = FakeNetwork::new();
        let (mut first, mut second) = network.links();

        network.lose_next_packets(2);
        first.send(&[1]).unwrap();
        first.send(&[2]).unwrap();
        first.send(&[3]).unwrap();

        assert_eq!(second.receive().unwrap(), Some(vec![3]));
    }
}
