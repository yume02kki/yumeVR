//! Positions are in metres and rotations are quaternions.
//! Directions match OpenXR: x is right, y is up and -z is forward.
//! Times are in nanoseconds. PC time and HMD time come from different clocks.

mod controller;
mod eye;
mod pose;
mod pose_math;
mod time;
mod trackers;

pub use controller::ControllerState;
pub use eye::{EYE_DISTANCE, Eye, FieldOfView, field_of_view};
pub use pose::{Pose, Position, Rotation};
pub use time::{HmdTime, PcTime};
pub use trackers::{TRACKER_COUNT, TrackerPoses, TrackerRole};
