//! Moves the window with your hand while you hold the side button.

use crate::controllers::Pointer;
use glam::{EulerRot, Mat4, Quat, Vec3};

const NEAREST: f32 = 0.3;
const FARTHEST: f32 = 4.0;
const NEAREST_TO_HEAD: f32 = 0.5;
/// The middle of the window stays between these heights, so it never sinks into the floor.
const LOWEST: f32 = 0.6;
const HIGHEST: f32 = 2.5;

const STICK_IS_AT_REST: f32 = 0.2;
const PUSH_SPEED: f32 = 1.0;
const SECONDS_TO_FACE_YOU: f32 = 0.1;
/// Smaller moves than this, in meters, are mostly your hand shaking.
const SHAKING: f32 = 0.02;

pub struct Grab {
    hand: usize,
    /// How far along the ray you hold the window.
    distance: f32,
    /// The point that you hold, seen from the middle of the window.
    pub point: Vec3,
}

impl Grab {
    pub fn new(pointer: &Pointer, window: Mat4, point: Vec3) -> Grab {
        Grab {
            hand: pointer.hand,
            distance: point.distance(pointer.aim.w_axis.truncate()),
            point: window.inverse().transform_point3(point),
        }
    }

    pub fn is_held_by(&self, pointer: &Pointer) -> bool {
        self.hand == pointer.hand && pointer.side_button_is_held
    }

    /// The window's next place. The point you hold stays on the ray, and the window turns to you.
    pub fn move_window(
        &mut self,
        window: Mat4,
        pointer: &Pointer,
        head: Vec3,
        seconds: f32,
    ) -> Mat4 {
        self.push_or_pull(pointer.stick, seconds);
        let (_, turn, middle) = window.to_scale_rotation_translation();

        let turn_now = 1.0 - (-seconds / SECONDS_TO_FACE_YOU).exp();
        let next_turn = turn.slerp(turn_towards(head - middle), turn_now);

        let point = window.transform_point3(self.point);
        let goal = pointer.aim.transform_point3(Vec3::NEG_Z * self.distance);
        let move_now = (goal.distance(point) / SHAKING).min(1.0);
        let next_point = point.lerp(goal, move_now);

        let from_head = next_point - next_turn * self.point - head;
        let mut next_middle = head + from_head.clamp_length_min(NEAREST_TO_HEAD);
        next_middle.y = next_middle.y.clamp(LOWEST, HIGHEST);
        Mat4::from_rotation_translation(next_turn, next_middle)
    }

    /// The thumbstick moves it farther or nearer, as far as your arm can't.
    fn push_or_pull(&mut self, stick: f32, seconds: f32) {
        if stick.abs() < STICK_IS_AT_REST {
            return;
        }
        let distance = self.distance * (stick * PUSH_SPEED * seconds).exp();
        self.distance = distance.clamp(NEAREST, FARTHEST);
    }
}

/// Turns the window's front in this direction, without tilting it sideways.
fn turn_towards(direction: Vec3) -> Quat {
    let sideways = direction.x.atan2(direction.z);
    let up = direction.y.atan2(direction.x.hypot(direction.z));
    Quat::from_euler(EulerRot::YXZ, sideways, -up, 0.0)
}
