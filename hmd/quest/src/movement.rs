//! Turns what the HMD knows about your head and hands into the message for the PC.

use crate::hmd::{Frame, pose_of};
use openxr as xr;
use yume_common::{ControllerState, Pose, Position, Rotation};
use yume_protocol::PoseMessage;

/// While the menu is open your presses are for the menu, so the game sees none.
pub fn movement_for_the_pc(frame: &Frame, menu_is_open: bool) -> PoseMessage {
    let mut movement = PoseMessage {
        left_input: ControllerState::RELEASED,
        right_input: ControllerState::RELEASED,
        head: frame.head.map(pose_for_the_pc),
        left_controller: None,
        right_controller: None,
    };
    if !menu_is_open {
        movement.left_input = frame.inputs[0];
        movement.right_input = frame.inputs[1];
    }
    for pointer in &frame.pointers {
        let pose = Some(pose_for_the_pc(pose_of(pointer.grip)));
        match pointer.hand {
            0 => movement.left_controller = pose,
            _ => movement.right_controller = pose,
        }
    }
    movement
}

/// OpenXR and the PC use the same directions, so the numbers stay as they are.
fn pose_for_the_pc(pose: xr::Posef) -> Pose {
    Pose {
        position: Position {
            x: pose.position.x,
            y: pose.position.y,
            z: pose.position.z,
        },
        rotation: Rotation {
            x: pose.orientation.x,
            y: pose.orientation.y,
            z: pose.orientation.z,
            w: pose.orientation.w,
        },
    }
}
