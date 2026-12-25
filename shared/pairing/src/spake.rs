use crate::{PairKey, Pin};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use yume_protocol::SPAKE_SIZE;

const HMD_NAME: &[u8] = b"yumevr hmd";
const PC_NAME: &[u8] = b"yumevr pc";

pub(crate) struct HmdSpake {
    state: Spake2<Ed25519Group>,
    pub(crate) message: [u8; SPAKE_SIZE],
}

pub(crate) fn start_as_hmd(pin: Pin) -> HmdSpake {
    let (state, message) = Spake2::<Ed25519Group>::start_a(
        &Password::new(pin.as_bytes()),
        &Identity::new(HMD_NAME),
        &Identity::new(PC_NAME),
    );
    HmdSpake {
        state,
        message: as_array(&message),
    }
}

impl HmdSpake {
    pub(crate) fn finish(self, pc_message: &[u8; SPAKE_SIZE]) -> Option<PairKey> {
        let key = self.state.finish(pc_message).ok()?;
        Some(PairKey(key.try_into().ok()?))
    }
}

pub(crate) fn answer_as_pc(
    pin: Pin,
    hmd_message: &[u8; SPAKE_SIZE],
) -> Option<([u8; SPAKE_SIZE], PairKey)> {
    let (state, message) = Spake2::<Ed25519Group>::start_b(
        &Password::new(pin.as_bytes()),
        &Identity::new(HMD_NAME),
        &Identity::new(PC_NAME),
    );
    let key = state.finish(hmd_message).ok()?;
    Some((as_array(&message), PairKey(key.try_into().ok()?)))
}

fn as_array(message: &[u8]) -> [u8; SPAKE_SIZE] {
    message
        .try_into()
        .expect("a spake2 message on ed25519 is 33 bytes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(text: &str) -> Pin {
        Pin::from_text(text).unwrap()
    }

    #[test]
    fn the_same_pin_gives_both_sides_the_same_key() {
        let hmd = start_as_hmd(pin("1234"));
        let hmd_message = hmd.message;
        let (pc_message, pc_key) = answer_as_pc(pin("1234"), &hmd_message).unwrap();

        let hmd_key = hmd.finish(&pc_message).unwrap();

        assert!(hmd_key == pc_key);
    }

    #[test]
    fn a_different_pin_gives_different_keys() {
        let hmd = start_as_hmd(pin("1234"));
        let hmd_message = hmd.message;
        let (pc_message, pc_key) = answer_as_pc(pin("1235"), &hmd_message).unwrap();

        let hmd_key = hmd.finish(&pc_message).unwrap();

        assert!(hmd_key != pc_key);
    }

    #[test]
    fn a_message_that_is_not_a_point_is_refused() {
        assert!(answer_as_pc(pin("1234"), &[0xFF; 33]).is_none());
    }
}
