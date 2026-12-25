use crate::PairKey;
use crate::keys::{key_for_messages_to_the_hmd, key_for_messages_to_the_pc};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use yume_protocol::{MessageType, RANDOM_SIZE};

const NONCE_SIZE: usize = 12;
const SIGNED_SIZE: usize = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Hmd,
    Pc,
}

pub struct Session {
    sending: ChaCha20Poly1305,
    receiving: ChaCha20Poly1305,
    newest_received: Vec<(MessageType, u32)>,
}

impl Session {
    pub fn new(
        key: &PairKey,
        hmd_random: &[u8; RANDOM_SIZE],
        pc_random: &[u8; RANDOM_SIZE],
        side: Side,
    ) -> Session {
        let to_pc = key_for_messages_to_the_pc(key, hmd_random, pc_random);
        let to_hmd = key_for_messages_to_the_hmd(key, hmd_random, pc_random);
        let (sending, receiving) = match side {
            Side::Hmd => (to_pc, to_hmd),
            Side::Pc => (to_hmd, to_pc),
        };
        Session {
            sending: ChaCha20Poly1305::new(Key::from_slice(&sending)),
            receiving: ChaCha20Poly1305::new(Key::from_slice(&receiving)),
            newest_received: Vec::new(),
        }
    }

    pub fn seal(
        &self,
        message_type: MessageType,
        counter: u32,
        timestamp_nanos: u64,
        body: &[u8],
    ) -> Vec<u8> {
        let payload = Payload {
            msg: body,
            aad: &signed_with_it(message_type, counter, timestamp_nanos),
        };
        self.sending
            .encrypt(Nonce::from_slice(&nonce(counter)), payload)
            .expect("a message body is far shorter than chacha20 allows")
    }

    pub fn open(
        &mut self,
        message_type: MessageType,
        counter: u32,
        timestamp_nanos: u64,
        sealed_body: &[u8],
    ) -> Option<Vec<u8>> {
        let payload = Payload {
            msg: sealed_body,
            aad: &signed_with_it(message_type, counter, timestamp_nanos),
        };
        let nonce = nonce(counter);
        let body = self
            .receiving
            .decrypt(Nonce::from_slice(&nonce), payload)
            .ok()?;
        if !self.is_newer_than_the_last(message_type, counter) {
            return None;
        }
        Some(body)
    }

    fn is_newer_than_the_last(&mut self, message_type: MessageType, counter: u32) -> bool {
        for (seen_type, newest_counter) in self.newest_received.iter_mut() {
            if *seen_type != message_type {
                continue;
            }
            if counter <= *newest_counter {
                return false;
            }
            *newest_counter = counter;
            return true;
        }
        self.newest_received.push((message_type, counter));
        true
    }
}

fn nonce(counter: u32) -> [u8; NONCE_SIZE] {
    let mut nonce = [0; NONCE_SIZE];
    nonce[..4].copy_from_slice(&counter.to_le_bytes());
    nonce
}

fn signed_with_it(
    message_type: MessageType,
    counter: u32,
    timestamp_nanos: u64,
) -> [u8; SIGNED_SIZE] {
    let mut signed = [0; SIGNED_SIZE];
    signed[0] = message_type.to_byte();
    signed[1..5].copy_from_slice(&counter.to_le_bytes());
    signed[5..13].copy_from_slice(&timestamp_nanos.to_le_bytes());
    signed
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: PairKey = PairKey([9; 32]);

    fn both_sides() -> (Session, Session) {
        let hmd = Session::new(&KEY, &[1; 16], &[2; 16], Side::Hmd);
        let pc = Session::new(&KEY, &[1; 16], &[2; 16], Side::Pc);
        (hmd, pc)
    }

    #[test]
    fn what_one_side_seals_the_other_opens() {
        let (hmd, mut pc) = both_sides();

        let sealed = hmd.seal(MessageType::Pose, 5, 99, b"hello");

        assert_eq!(sealed.len(), 5 + 16);
        assert_ne!(&sealed[..5], b"hello");
        assert_eq!(
            pc.open(MessageType::Pose, 5, 99, &sealed),
            Some(b"hello".to_vec())
        );
    }

    #[test]
    fn a_side_cannot_open_its_own_message() {
        let (mut hmd, _pc) = both_sides();

        let sealed = hmd.seal(MessageType::Pose, 5, 99, b"hello");

        assert_eq!(hmd.open(MessageType::Pose, 5, 99, &sealed), None);
    }

    #[test]
    fn a_changed_byte_or_header_is_refused() {
        let (hmd, mut pc) = both_sides();
        let sealed = hmd.seal(MessageType::Pose, 5, 99, b"hello");
        let mut changed = sealed.clone();
        changed[0] ^= 1;

        assert_eq!(pc.open(MessageType::Pose, 5, 99, &changed), None);
        assert_eq!(pc.open(MessageType::Pose, 6, 99, &sealed), None);
        assert_eq!(pc.open(MessageType::Pose, 5, 98, &sealed), None);
        assert_eq!(pc.open(MessageType::VideoFrame, 5, 99, &sealed), None);
        assert!(pc.open(MessageType::Pose, 5, 99, &sealed).is_some());
    }

    #[test]
    fn a_message_played_again_is_refused() {
        let (hmd, mut pc) = both_sides();
        let sealed = hmd.seal(MessageType::Pose, 5, 99, b"hello");

        assert!(pc.open(MessageType::Pose, 5, 99, &sealed).is_some());
        assert_eq!(pc.open(MessageType::Pose, 5, 99, &sealed), None);
    }

    #[test]
    fn an_older_message_of_another_type_is_still_accepted() {
        let (hmd, mut pc) = both_sides();
        let pose = hmd.seal(MessageType::Pose, 9, 0, b"pose");
        let sound = hmd.seal(MessageType::MicSound, 8, 0, b"sound");

        assert!(pc.open(MessageType::Pose, 9, 0, &pose).is_some());
        assert!(pc.open(MessageType::MicSound, 8, 0, &sound).is_some());
    }

    #[test]
    fn another_session_cannot_open_it() {
        let (hmd, _pc) = both_sides();
        let mut later_pc = Session::new(&KEY, &[1; 16], &[3; 16], Side::Pc);

        let sealed = hmd.seal(MessageType::Pose, 5, 99, b"hello");

        assert_eq!(later_pc.open(MessageType::Pose, 5, 99, &sealed), None);
    }
}
