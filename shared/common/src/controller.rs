#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControllerState {
    pub primary_button: bool,
    pub secondary_button: bool,
    pub menu_button: bool,
    pub stick_click: bool,
    pub trigger: f32,
    pub grip: f32,
    pub stick_x: f32,
    pub stick_y: f32,
}

impl ControllerState {
    pub const RELEASED: ControllerState = ControllerState {
        primary_button: false,
        secondary_button: false,
        menu_button: false,
        stick_click: false,
        trigger: 0.0,
        grip: 0.0,
        stick_x: 0.0,
        stick_y: 0.0,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn released_has_nothing_pressed_or_moved() {
        let state = ControllerState::RELEASED;

        assert!(!state.primary_button);
        assert!(!state.secondary_button);
        assert!(!state.menu_button);
        assert!(!state.stick_click);
        assert_eq!(state.trigger, 0.0);
        assert_eq!(state.grip, 0.0);
        assert_eq!(state.stick_x, 0.0);
        assert_eq!(state.stick_y, 0.0);
    }
}
