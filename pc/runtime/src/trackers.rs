use yume_common::TrackerRole;

pub const TRACKER_EXTENSION: &str = "XR_HTCX_vive_tracker_interaction";
pub const TRACKER_PROFILE: &str = "/interaction_profiles/htc/vive_tracker_htcx";

const ROLE_START: &str = "/user/vive_tracker_htcx/role/";
const SERIAL_START: &str = "/user/vive_tracker_htcx/serial/yumevr_";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackerPath {
    Tracker(TrackerRole),
    RoleWithoutATracker,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackerBinding {
    pub action: u64,
    pub role: TrackerRole,
    pub path: String,
}

pub fn role_path(role: TrackerRole) -> String {
    format!("{ROLE_START}{}", name_of(role))
}

pub fn persistent_path(role: TrackerRole) -> String {
    format!("{SERIAL_START}{}", name_of(role))
}

pub fn tracker_at(path: &str) -> Option<TrackerPath> {
    let name = match path.strip_prefix(ROLE_START) {
        Some(name) => name,
        None => path.strip_prefix(SERIAL_START)?,
    };
    if name.contains('/') {
        return None;
    }
    match role_named(name) {
        Some(role) => Some(TrackerPath::Tracker(role)),
        None => Some(TrackerPath::RoleWithoutATracker),
    }
}

pub fn role_posed_by(binding_path: &str) -> Option<TrackerRole> {
    let rest = binding_path.strip_prefix(ROLE_START)?;
    let (name, input) = rest.split_once('/')?;
    if input != "input/grip/pose" && input != "input/grip" {
        return None;
    }
    role_named(name)
}

fn name_of(role: TrackerRole) -> &'static str {
    match role {
        TrackerRole::Waist => "waist",
        TrackerRole::LeftFoot => "left_foot",
        TrackerRole::RightFoot => "right_foot",
    }
}

fn role_named(name: &str) -> Option<TrackerRole> {
    TrackerRole::ALL
        .into_iter()
        .find(|role| name_of(*role) == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_has_a_role_path_and_a_lasting_path() {
        assert_eq!(
            role_path(TrackerRole::LeftFoot),
            "/user/vive_tracker_htcx/role/left_foot"
        );
        assert_eq!(
            persistent_path(TrackerRole::Waist),
            "/user/vive_tracker_htcx/serial/yumevr_waist"
        );
    }

    #[test]
    fn both_paths_lead_back_to_the_tracker() {
        for role in TrackerRole::ALL {
            let tracker = Some(TrackerPath::Tracker(role));
            assert_eq!(tracker_at(&role_path(role)), tracker);
            assert_eq!(tracker_at(&persistent_path(role)), tracker);
        }
    }

    #[test]
    fn a_role_we_have_no_tracker_for_is_still_a_tracker_path() {
        assert_eq!(
            tracker_at("/user/vive_tracker_htcx/role/chest"),
            Some(TrackerPath::RoleWithoutATracker)
        );
    }

    #[test]
    fn other_paths_are_not_trackers() {
        assert_eq!(tracker_at("/user/hand/left"), None);
        assert_eq!(tracker_at("/user/vive_tracker_htcx/role/waist/input"), None);
    }

    #[test]
    fn a_grip_pose_binding_names_its_role() {
        assert_eq!(
            role_posed_by("/user/vive_tracker_htcx/role/waist/input/grip/pose"),
            Some(TrackerRole::Waist)
        );
        assert_eq!(
            role_posed_by("/user/vive_tracker_htcx/role/right_foot/input/grip"),
            Some(TrackerRole::RightFoot)
        );
        assert_eq!(
            role_posed_by("/user/vive_tracker_htcx/role/waist/input/trigger/click"),
            None
        );
        assert_eq!(
            role_posed_by("/user/vive_tracker_htcx/role/chest/input/grip/pose"),
            None
        );
        assert_eq!(role_posed_by("/user/hand/left/input/grip/pose"), None);
    }
}
