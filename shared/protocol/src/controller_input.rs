use crate::bytes::{read_f32, read_u32};
use yume_common::ControllerState;

pub const CONTROLLER_INPUT_SIZE: usize = 20;

const PRIMARY_BUTTON_BIT: u32 = 1 << 0;
const SECONDARY_BUTTON_BIT: u32 = 1 << 1;
const MENU_BUTTON_BIT: u32 = 1 << 2;
const STICK_CLICK_BIT: u32 = 1 << 3;
const PRIMARY_TOUCH_BIT: u32 = 1 << 4;
const SECONDARY_TOUCH_BIT: u32 = 1 << 5;
const STICK_TOUCH_BIT: u32 = 1 << 6;
const TRIGGER_TOUCH_BIT: u32 = 1 << 7;
const THUMB_REST_TOUCH_BIT: u32 = 1 << 8;

pub(crate) fn controller_state_to_bytes(state: &ControllerState) -> [u8; CONTROLLER_INPUT_SIZE] {
    let mut bytes = [0; CONTROLLER_INPUT_SIZE];
    bytes[0..4].copy_from_slice(&buttons_to_bits(state).to_le_bytes());
    bytes[4..8].copy_from_slice(&state.trigger.to_le_bytes());
    bytes[8..12].copy_from_slice(&state.grip.to_le_bytes());
    bytes[12..16].copy_from_slice(&state.stick_x.to_le_bytes());
    bytes[16..20].copy_from_slice(&state.stick_y.to_le_bytes());
    bytes
}

pub(crate) fn read_controller_state(bytes: &[u8], start: usize) -> ControllerState {
    let bits = read_u32(bytes, start);
    ControllerState {
        primary_button: bits & PRIMARY_BUTTON_BIT != 0,
        secondary_button: bits & SECONDARY_BUTTON_BIT != 0,
        menu_button: bits & MENU_BUTTON_BIT != 0,
        stick_click: bits & STICK_CLICK_BIT != 0,
        primary_touch: bits & PRIMARY_TOUCH_BIT != 0,
        secondary_touch: bits & SECONDARY_TOUCH_BIT != 0,
        stick_touch: bits & STICK_TOUCH_BIT != 0,
        trigger_touch: bits & TRIGGER_TOUCH_BIT != 0,
        thumb_rest_touch: bits & THUMB_REST_TOUCH_BIT != 0,
        trigger: read_f32(bytes, start + 4),
        grip: read_f32(bytes, start + 8),
        stick_x: read_f32(bytes, start + 12),
        stick_y: read_f32(bytes, start + 16),
    }
}

fn buttons_to_bits(state: &ControllerState) -> u32 {
    let each_bit = [
        (state.primary_button, PRIMARY_BUTTON_BIT),
        (state.secondary_button, SECONDARY_BUTTON_BIT),
        (state.menu_button, MENU_BUTTON_BIT),
        (state.stick_click, STICK_CLICK_BIT),
        (state.primary_touch, PRIMARY_TOUCH_BIT),
        (state.secondary_touch, SECONDARY_TOUCH_BIT),
        (state.stick_touch, STICK_TOUCH_BIT),
        (state.trigger_touch, TRIGGER_TOUCH_BIT),
        (state.thumb_rest_touch, THUMB_REST_TOUCH_BIT),
    ];
    let mut bits = 0;
    for (is_set, bit) in each_bit {
        if is_set {
            bits |= bit;
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: ControllerState = ControllerState {
        primary_button: true,
        secondary_button: false,
        menu_button: false,
        stick_click: true,
        primary_touch: true,
        secondary_touch: false,
        stick_touch: false,
        trigger_touch: true,
        thumb_rest_touch: true,
        trigger: 1.0,
        grip: 0.5,
        stick_x: -0.5,
        stick_y: 0.0,
    };

    const SAMPLE_BYTES: [u8; CONTROLLER_INPUT_SIZE] = [
        153, 1, 0, 0, 0, 0, 128, 63, 0, 0, 0, 63, 0, 0, 0, 191, 0, 0, 0, 0,
    ];

    #[test]
    fn buttons_come_first_then_the_four_decimals() {
        assert_eq!(controller_state_to_bytes(&SAMPLE), SAMPLE_BYTES);
    }

    #[test]
    fn controller_input_reads_back() {
        assert_eq!(read_controller_state(&SAMPLE_BYTES, 0), SAMPLE);
    }

    #[test]
    fn each_button_has_its_own_bit() {
        let mut state = ControllerState::RELEASED;
        state.secondary_button = true;
        assert_eq!(controller_state_to_bytes(&state)[0], 2);

        let mut state = ControllerState::RELEASED;
        state.menu_button = true;
        assert_eq!(controller_state_to_bytes(&state)[0], 4);
    }

    #[test]
    fn unused_button_bits_are_ignored() {
        let mut bytes = controller_state_to_bytes(&ControllerState::RELEASED);
        bytes[3] = 128;

        assert_eq!(read_controller_state(&bytes, 0), ControllerState::RELEASED);
    }
}
