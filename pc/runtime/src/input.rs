use crate::actions::Actions;
use crate::bindings::{Binding, Source, number_from};
use openxr_sys as xr;
use yume_ipc::{Side, Tracking};

const PRESSED_FROM: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Value {
    pub x: f32,
    pub y: f32,
    pub active: bool,
    pub changed: bool,
    pub last_change_nanos: i64,
}

struct Held {
    action: u64,
    side: Side,
    value: Value,
}

#[derive(Default)]
pub struct Inputs {
    held: Vec<Held>,
}

impl Inputs {
    pub fn sync(
        &mut self,
        bindings: &[Binding],
        actions: &Actions,
        tracking: &Tracking,
        now_nanos: i64,
    ) {
        let mut synced = Vec::new();
        for binding in bindings {
            let already_done = synced
                .iter()
                .any(|held: &Held| held.action == binding.action && held.side == binding.side);
            if already_done || binding.source == Source::Vibration {
                continue;
            }
            let Ok(kind) = actions.kind_of(binding.action) else {
                continue;
            };
            let (x, y) = read(bindings, binding.action, binding.side, kind, tracking);
            let before = self.value(binding.action, Some(binding.side));
            let mut value = Value {
                x,
                y,
                active: tracking.hand(binding.side).pose.is_some(),
                changed: false,
                last_change_nanos: before.last_change_nanos,
            };
            if !value.active {
                value.x = 0.0;
                value.y = 0.0;
            }
            if value.x != before.x || value.y != before.y {
                value.changed = true;
                value.last_change_nanos = now_nanos;
            }
            synced.push(Held {
                action: binding.action,
                side: binding.side,
                value,
            });
        }
        self.held = synced;
    }

    pub fn release_everything(&mut self) {
        self.held.clear();
    }

    pub fn value(&self, action: u64, side: Option<Side>) -> Value {
        let mut combined = Value::default();
        for held in &self.held {
            let wanted_side = side.is_none() || side == Some(held.side);
            if held.action != action || !wanted_side {
                continue;
            }
            let value = held.value;
            if !combined.active || size(value) > size(combined) {
                combined.x = value.x;
                combined.y = value.y;
            }
            combined.active = combined.active || value.active;
            combined.changed = combined.changed || value.changed;
            combined.last_change_nanos = combined.last_change_nanos.max(value.last_change_nanos);
        }
        combined
    }
}

fn read(
    bindings: &[Binding],
    action: u64,
    side: Side,
    kind: xr::ActionType,
    tracking: &Tracking,
) -> (f32, f32) {
    let input = &tracking.hand(side).input;
    let mut x: f32 = 0.0;
    let mut y: f32 = 0.0;
    for binding in bindings {
        if binding.action != action || binding.side != side {
            continue;
        }
        if binding.source == Source::Stick {
            x = input.stick_x;
            y = input.stick_y;
        } else if number_from(binding.source, input).abs() > x.abs() {
            x = number_from(binding.source, input);
        }
    }
    if kind == xr::ActionType::BOOLEAN_INPUT {
        x = if x > PRESSED_FROM { 1.0 } else { 0.0 };
    }
    (x, y)
}

fn size(value: Value) -> f32 {
    value.x.abs() + value.y.abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::{ControllerState, Pose};
    use yume_ipc::Hand;

    const SET: u64 = 1;
    const GRAB: u64 = 10;
    const QUIT: u64 = 11;
    const MOVE: u64 = 12;
    const HAND_POSE: u64 = 13;
    const LATER: i64 = 2_000;

    fn actions() -> Actions {
        let mut actions = Actions::default();
        actions.add_set(SET, "gameplay").unwrap();
        let kinds = [
            (GRAB, "grab", xr::ActionType::FLOAT_INPUT),
            (QUIT, "quit", xr::ActionType::BOOLEAN_INPUT),
            (MOVE, "move", xr::ActionType::VECTOR2F_INPUT),
            (HAND_POSE, "hand_pose", xr::ActionType::POSE_INPUT),
        ];
        for (handle, name, kind) in kinds {
            actions.add_action(SET, handle, name, kind).unwrap();
        }
        actions
    }

    fn binding(action: u64, side: Side, source: Source) -> Binding {
        Binding {
            action,
            path: String::new(),
            side,
            source,
        }
    }

    fn bindings() -> Vec<Binding> {
        vec![
            binding(GRAB, Side::Left, Source::Grip),
            binding(GRAB, Side::Right, Source::Grip),
            binding(QUIT, Side::Left, Source::Menu),
            binding(QUIT, Side::Right, Source::Trigger),
            binding(MOVE, Side::Left, Source::Stick),
            binding(HAND_POSE, Side::Left, Source::Pose),
            binding(HAND_POSE, Side::Right, Source::Pose),
            binding(GRAB, Side::Right, Source::Vibration),
        ]
    }

    fn both_hands(left: ControllerState, right: ControllerState) -> Tracking {
        Tracking {
            game_should_stop: false,
            eye_distance: 0.063,
            head: Some(Pose::IDENTITY),
            left: Hand {
                pose: Some(Pose::IDENTITY),
                input: left,
            },
            right: Hand {
                pose: Some(Pose::IDENTITY),
                input: right,
            },
            trackers: yume_common::TrackerPoses::NONE,
        }
    }

    fn synced_with(left: ControllerState, right: ControllerState) -> Inputs {
        let mut inputs = Inputs::default();
        inputs.sync(&bindings(), &actions(), &both_hands(left, right), 1_000);
        inputs
    }

    fn squeezing(grip: f32) -> ControllerState {
        let mut input = ControllerState::RELEASED;
        input.grip = grip;
        input
    }

    #[test]
    fn before_the_first_sync_nothing_is_active() {
        let inputs = Inputs::default();

        assert_eq!(inputs.value(GRAB, None), Value::default());
    }

    #[test]
    fn a_number_is_read_from_the_hand_that_was_asked_for() {
        let inputs = synced_with(squeezing(0.25), squeezing(0.75));

        assert_eq!(inputs.value(GRAB, Some(Side::Left)).x, 0.25);
        assert_eq!(inputs.value(GRAB, Some(Side::Right)).x, 0.75);
        assert!(inputs.value(GRAB, Some(Side::Left)).active);
    }

    #[test]
    fn without_a_hand_the_larger_value_wins() {
        let inputs = synced_with(squeezing(0.25), squeezing(0.75));

        assert_eq!(inputs.value(GRAB, None).x, 0.75);
    }

    #[test]
    fn a_button_action_is_pressed_past_half_way() {
        let mut half_pulled = ControllerState::RELEASED;
        half_pulled.trigger = 0.4;
        let mut pulled = ControllerState::RELEASED;
        pulled.trigger = 0.6;

        let not_yet = synced_with(ControllerState::RELEASED, half_pulled);
        let pressed = synced_with(ControllerState::RELEASED, pulled);

        assert_eq!(not_yet.value(QUIT, Some(Side::Right)).x, 0.0);
        assert_eq!(pressed.value(QUIT, Some(Side::Right)).x, 1.0);
    }

    #[test]
    fn a_stick_gives_both_directions() {
        let mut pushed = ControllerState::RELEASED;
        pushed.stick_x = -0.5;
        pushed.stick_y = 1.0;

        let inputs = synced_with(pushed, ControllerState::RELEASED);

        let value = inputs.value(MOVE, None);
        assert_eq!((value.x, value.y), (-0.5, 1.0));
    }

    #[test]
    fn a_change_is_reported_once_with_its_time() {
        let mut inputs = synced_with(squeezing(0.0), squeezing(0.0));
        let pressed = both_hands(squeezing(0.0), squeezing(1.0));

        inputs.sync(&bindings(), &actions(), &pressed, LATER);
        let first = inputs.value(GRAB, Some(Side::Right));
        inputs.sync(&bindings(), &actions(), &pressed, LATER + 500);
        let second = inputs.value(GRAB, Some(Side::Right));

        assert!(first.changed);
        assert_eq!(first.last_change_nanos, LATER);
        assert!(!second.changed);
        assert_eq!(second.last_change_nanos, LATER);
    }

    #[test]
    fn a_hand_that_is_not_tracked_is_not_active_and_reads_zero() {
        let mut tracking = both_hands(squeezing(1.0), squeezing(1.0));
        tracking.left.pose = None;
        let mut inputs = Inputs::default();

        inputs.sync(&bindings(), &actions(), &tracking, 1_000);

        assert!(!inputs.value(GRAB, Some(Side::Left)).active);
        assert_eq!(inputs.value(GRAB, Some(Side::Left)).x, 0.0);
        assert!(inputs.value(GRAB, None).active);
        assert!(!inputs.value(HAND_POSE, Some(Side::Left)).active);
        assert!(inputs.value(HAND_POSE, Some(Side::Right)).active);
    }

    #[test]
    fn an_action_that_is_not_bound_is_not_active() {
        let inputs = synced_with(squeezing(1.0), squeezing(1.0));

        assert!(!inputs.value(MOVE, Some(Side::Right)).active);
        assert!(!inputs.value(999, None).active);
    }

    #[test]
    fn releasing_everything_makes_every_action_inactive() {
        let mut inputs = synced_with(squeezing(1.0), squeezing(1.0));

        inputs.release_everything();

        assert_eq!(inputs.value(GRAB, None), Value::default());
    }
}
