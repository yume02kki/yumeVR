use crate::Pose;

pub const TRACKER_COUNT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackerRole {
    Waist,
    LeftFoot,
    RightFoot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackerPoses {
    poses: [Option<Pose>; TRACKER_COUNT],
}

impl TrackerRole {
    pub const ALL: [TrackerRole; TRACKER_COUNT] = [
        TrackerRole::Waist,
        TrackerRole::LeftFoot,
        TrackerRole::RightFoot,
    ];

    fn place(self) -> usize {
        match self {
            TrackerRole::Waist => 0,
            TrackerRole::LeftFoot => 1,
            TrackerRole::RightFoot => 2,
        }
    }
}

impl TrackerPoses {
    pub const NONE: TrackerPoses = TrackerPoses {
        poses: [None; TRACKER_COUNT],
    };

    pub fn of(&self, role: TrackerRole) -> Option<Pose> {
        self.poses[role.place()]
    }

    pub fn set(&mut self, role: TrackerRole, pose: Option<Pose>) {
        self.poses[role.place()] = pose;
    }

    pub fn count(&self) -> usize {
        self.poses.iter().flatten().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_is_kept_for_the_role_it_was_set_for() {
        let mut poses = TrackerPoses::NONE;

        poses.set(TrackerRole::LeftFoot, Some(Pose::IDENTITY));

        assert_eq!(poses.of(TrackerRole::LeftFoot), Some(Pose::IDENTITY));
        assert_eq!(poses.of(TrackerRole::Waist), None);
        assert_eq!(poses.of(TrackerRole::RightFoot), None);
        assert_eq!(poses.count(), 1);
    }

    #[test]
    fn a_tracker_can_go_away_again() {
        let mut poses = TrackerPoses::NONE;
        poses.set(TrackerRole::Waist, Some(Pose::IDENTITY));

        poses.set(TrackerRole::Waist, None);

        assert_eq!(poses, TrackerPoses::NONE);
    }
}
