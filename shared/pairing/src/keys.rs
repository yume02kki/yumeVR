use hmac::{Hmac, Mac};
use sha2::Sha256;
use yume_protocol::{HMD_ID_SIZE, PROOF_SIZE, RANDOM_SIZE, SPAKE_SIZE};

pub const KEY_SIZE: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PairKey(pub [u8; KEY_SIZE]);

pub(crate) struct PairingSoFar<'a> {
    pub(crate) hmd_id: &'a [u8; HMD_ID_SIZE],
    pub(crate) hmd_spake: &'a [u8; SPAKE_SIZE],
    pub(crate) pc_spake: &'a [u8; SPAKE_SIZE],
}

pub(crate) fn pc_pair_proof(key: &PairKey, so_far: &PairingSoFar) -> [u8; PROOF_SIZE] {
    pair_proof(key, "yumevr pair pc", so_far)
}

pub(crate) fn hmd_pair_proof(key: &PairKey, so_far: &PairingSoFar) -> [u8; PROOF_SIZE] {
    pair_proof(key, "yumevr pair hmd", so_far)
}

pub(crate) fn session_proof(
    key: &PairKey,
    hmd_random: &[u8; RANDOM_SIZE],
    pc_random: &[u8; RANDOM_SIZE],
) -> [u8; PROOF_SIZE] {
    keyed_hash(key, "yumevr session pc", &[hmd_random, pc_random])
}

pub(crate) fn key_for_messages_to_the_pc(
    key: &PairKey,
    hmd_random: &[u8; RANDOM_SIZE],
    pc_random: &[u8; RANDOM_SIZE],
) -> [u8; KEY_SIZE] {
    keyed_hash(key, "yumevr key to pc", &[hmd_random, pc_random])
}

pub(crate) fn key_for_messages_to_the_hmd(
    key: &PairKey,
    hmd_random: &[u8; RANDOM_SIZE],
    pc_random: &[u8; RANDOM_SIZE],
) -> [u8; KEY_SIZE] {
    keyed_hash(key, "yumevr key to hmd", &[hmd_random, pc_random])
}

pub(crate) fn is_same(one: &[u8; PROOF_SIZE], other: &[u8; PROOF_SIZE]) -> bool {
    let mut difference = 0;
    for position in 0..PROOF_SIZE {
        difference |= one[position] ^ other[position];
    }
    difference == 0
}

fn pair_proof(key: &PairKey, label: &str, so_far: &PairingSoFar) -> [u8; PROOF_SIZE] {
    keyed_hash(
        key,
        label,
        &[so_far.hmd_id, so_far.hmd_spake, so_far.pc_spake],
    )
}

fn keyed_hash(key: &PairKey, label: &str, parts: &[&[u8]]) -> [u8; KEY_SIZE] {
    let mut hash = Hmac::<Sha256>::new_from_slice(&key.0).expect("hmac takes a key of any length");
    hash.update(label.as_bytes());
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into_bytes().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: PairKey = PairKey([7; KEY_SIZE]);

    #[test]
    fn the_two_sides_prove_with_different_bytes() {
        let so_far = PairingSoFar {
            hmd_id: &[1; 16],
            hmd_spake: &[2; 33],
            pc_spake: &[3; 33],
        };

        assert_ne!(pc_pair_proof(&KEY, &so_far), hmd_pair_proof(&KEY, &so_far));
    }

    #[test]
    fn each_direction_gets_its_own_key() {
        let to_pc = key_for_messages_to_the_pc(&KEY, &[1; 16], &[2; 16]);
        let to_hmd = key_for_messages_to_the_hmd(&KEY, &[1; 16], &[2; 16]);

        assert_ne!(to_pc, to_hmd);
    }

    #[test]
    fn new_random_bytes_give_new_keys() {
        let first = key_for_messages_to_the_pc(&KEY, &[1; 16], &[2; 16]);
        let second = key_for_messages_to_the_pc(&KEY, &[1; 16], &[3; 16]);

        assert_ne!(first, second);
    }

    #[test]
    fn the_session_proof_is_hmac_sha256_of_the_label_and_both_randoms() {
        let proof = session_proof(&KEY, &[1; 16], &[2; 16]);

        let mut by_hand = Hmac::<Sha256>::new_from_slice(&[7; 32]).unwrap();
        by_hand.update(b"yumevr session pc");
        by_hand.update(&[1; 16]);
        by_hand.update(&[2; 16]);
        let expected: [u8; 32] = by_hand.finalize().into_bytes().into();
        assert_eq!(proof, expected);
    }

    #[test]
    fn is_same_sees_one_different_byte() {
        let mut other = [5; 32];
        assert!(is_same(&[5; 32], &other));
        other[31] = 6;
        assert!(!is_same(&[5; 32], &other));
    }
}
