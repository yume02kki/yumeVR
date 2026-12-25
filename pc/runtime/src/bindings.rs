use crate::trackers::{TRACKER_PROFILE, TrackerBinding};
use yume_common::ControllerState;
use yume_ipc::Side;

pub const TOUCH_PROFILE: &str = "/interaction_profiles/oculus/touch_controller";
pub const SIMPLE_PROFILE: &str = "/interaction_profiles/khr/simple_controller";

const LEFT_HAND: &str = "/user/hand/left";
const RIGHT_HAND: &str = "/user/hand/right";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Primary,
    Secondary,
    Menu,
    StickClick,
    PrimaryTouch,
    SecondaryTouch,
    StickTouch,
    TriggerTouch,
    ThumbRestTouch,
    Trigger,
    Grip,
    Stick,
    StickX,
    StickY,
    Pose,
    Vibration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub action: u64,
    pub path: String,
    pub side: Side,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub profile: String,
    pub bindings: Vec<Binding>,
    pub tracker_poses: Vec<TrackerBinding>,
}

pub fn side_of(hand_path: &str) -> Option<Side> {
    match hand_path {
        LEFT_HAND => Some(Side::Left),
        RIGHT_HAND => Some(Side::Right),
        _ => None,
    }
}

pub fn parse_binding(path: &str) -> Option<(Side, Source)> {
    let (side, rest) = match path.strip_prefix("/user/hand/left/") {
        Some(rest) => (Side::Left, rest),
        None => (Side::Right, path.strip_prefix("/user/hand/right/")?),
    };
    let source = match rest {
        "input/x/click" | "input/a/click" | "input/x" | "input/a" => Source::Primary,
        "input/y/click" | "input/b/click" | "input/y" | "input/b" => Source::Secondary,
        "input/menu/click" | "input/menu" => Source::Menu,
        "input/thumbstick/click" => Source::StickClick,
        "input/x/touch" | "input/a/touch" => Source::PrimaryTouch,
        "input/y/touch" | "input/b/touch" => Source::SecondaryTouch,
        "input/thumbstick/touch" => Source::StickTouch,
        "input/trigger/touch" => Source::TriggerTouch,
        "input/thumbrest/touch" => Source::ThumbRestTouch,
        "input/trigger/value" | "input/trigger/click" | "input/trigger" => Source::Trigger,
        "input/select/click" | "input/select" => Source::Trigger,
        "input/squeeze/value" | "input/squeeze/click" | "input/squeeze" => Source::Grip,
        "input/squeeze/force" => Source::Grip,
        "input/thumbstick" => Source::Stick,
        "input/thumbstick/x" => Source::StickX,
        "input/thumbstick/y" => Source::StickY,
        "input/grip/pose" | "input/aim/pose" | "input/grip" | "input/aim" => Source::Pose,
        "input/grip_surface/pose" | "input/grip_surface" => Source::Pose,
        "output/haptic" => Source::Vibration,
        _ => return None,
    };
    Some((side, source))
}

pub fn choose_profile(suggestions: &[Suggestion]) -> Option<&Suggestion> {
    for wanted in [TOUCH_PROFILE, SIMPLE_PROFILE] {
        let found = suggestions
            .iter()
            .find(|suggestion| suggestion.profile == wanted);
        if found.is_some() {
            return found;
        }
    }
    suggestions
        .iter()
        .find(|suggestion| suggestion.profile != TRACKER_PROFILE)
}

pub fn tracker_poses_in(suggestions: &[Suggestion]) -> Vec<TrackerBinding> {
    for suggestion in suggestions {
        if suggestion.profile == TRACKER_PROFILE {
            return suggestion.tracker_poses.clone();
        }
    }
    Vec::new()
}

pub fn number_from(source: Source, input: &ControllerState) -> f32 {
    match source {
        Source::Primary => as_number(input.primary_button),
        Source::Secondary => as_number(input.secondary_button),
        Source::Menu => as_number(input.menu_button),
        Source::StickClick => as_number(input.stick_click),
        Source::PrimaryTouch => as_number(input.primary_touch),
        Source::SecondaryTouch => as_number(input.secondary_touch),
        Source::StickTouch => as_number(input.stick_touch),
        Source::TriggerTouch => as_number(input.trigger_touch),
        Source::ThumbRestTouch => as_number(input.thumb_rest_touch),
        Source::Trigger => input.trigger,
        Source::Grip => input.grip,
        Source::StickX => input.stick_x,
        Source::StickY => input.stick_y,
        Source::Stick | Source::Pose | Source::Vibration => 0.0,
    }
}

pub fn readable_name(path: &str) -> String {
    let Some((side, _)) = parse_binding(path) else {
        return String::from(path);
    };
    let hand = match side {
        Side::Left => "Left Hand",
        Side::Right => "Right Hand",
    };
    let part = path.rsplit('/').find(|part| !is_a_detail(part));
    format!("{hand} {}", part.unwrap_or(""))
}

fn is_a_detail(part: &str) -> bool {
    matches!(
        part,
        "click" | "touch" | "value" | "force" | "pose" | "x" | "y"
    )
}

fn as_number(pressed: bool) -> f32 {
    if pressed { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggestion_for(profile: &str) -> Suggestion {
        Suggestion {
            profile: String::from(profile),
            bindings: Vec::new(),
            tracker_poses: Vec::new(),
        }
    }

    #[test]
    fn touch_controller_paths_are_understood() {
        let cases = [
            ("/user/hand/left/input/x/click", Side::Left, Source::Primary),
            (
                "/user/hand/right/input/a/click",
                Side::Right,
                Source::Primary,
            ),
            (
                "/user/hand/right/input/b/click",
                Side::Right,
                Source::Secondary,
            ),
            ("/user/hand/left/input/menu/click", Side::Left, Source::Menu),
            (
                "/user/hand/left/input/squeeze/value",
                Side::Left,
                Source::Grip,
            ),
            (
                "/user/hand/right/input/trigger/value",
                Side::Right,
                Source::Trigger,
            ),
            (
                "/user/hand/right/input/thumbstick",
                Side::Right,
                Source::Stick,
            ),
            (
                "/user/hand/left/input/thumbstick/x",
                Side::Left,
                Source::StickX,
            ),
            (
                "/user/hand/left/input/thumbstick/click",
                Side::Left,
                Source::StickClick,
            ),
            ("/user/hand/left/input/grip/pose", Side::Left, Source::Pose),
            ("/user/hand/right/input/aim/pose", Side::Right, Source::Pose),
            (
                "/user/hand/right/output/haptic",
                Side::Right,
                Source::Vibration,
            ),
        ];

        for (path, side, source) in cases {
            assert_eq!(parse_binding(path), Some((side, source)), "{path}");
        }
    }

    #[test]
    fn the_simple_controller_select_is_the_trigger() {
        assert_eq!(
            parse_binding("/user/hand/left/input/select/click"),
            Some((Side::Left, Source::Trigger))
        );
    }

    #[test]
    fn a_resting_finger_is_read_from_the_touch_paths() {
        let cases = [
            ("/user/hand/left/input/x/touch", Source::PrimaryTouch),
            ("/user/hand/left/input/y/touch", Source::SecondaryTouch),
            ("/user/hand/left/input/thumbstick/touch", Source::StickTouch),
            ("/user/hand/left/input/trigger/touch", Source::TriggerTouch),
            (
                "/user/hand/left/input/thumbrest/touch",
                Source::ThumbRestTouch,
            ),
        ];
        let mut input = ControllerState::RELEASED;
        input.thumb_rest_touch = true;

        for (path, source) in cases {
            assert_eq!(parse_binding(path), Some((Side::Left, source)));
        }
        assert_eq!(number_from(Source::ThumbRestTouch, &input), 1.0);
        assert_eq!(number_from(Source::TriggerTouch, &input), 0.0);
    }

    #[test]
    fn paths_the_controllers_do_not_have_are_not_understood() {
        assert_eq!(parse_binding("/user/hand/left/input/trackpad/x"), None);
        assert_eq!(parse_binding("/user/head/input/volume_up/click"), None);
        assert_eq!(parse_binding("/user/hand/left"), None);
    }

    #[test]
    fn the_hand_paths_name_a_side() {
        assert_eq!(side_of("/user/hand/left"), Some(Side::Left));
        assert_eq!(side_of("/user/hand/right"), Some(Side::Right));
        assert_eq!(side_of("/user/head"), None);
    }

    #[test]
    fn the_touch_profile_is_preferred_then_the_simple_one_then_any() {
        let index = suggestion_for("/interaction_profiles/valve/index_controller");
        let simple = suggestion_for(SIMPLE_PROFILE);
        let touch = suggestion_for(TOUCH_PROFILE);

        let all = [index.clone(), simple.clone(), touch.clone()];
        let without_touch = [index.clone(), simple.clone()];
        let only_index = [index.clone()];

        assert_eq!(choose_profile(&all), Some(&touch));
        assert_eq!(choose_profile(&without_touch), Some(&simple));
        assert_eq!(choose_profile(&only_index), Some(&index));
        assert_eq!(choose_profile(&[]), None);
    }

    #[test]
    fn buttons_read_as_one_or_zero_and_the_rest_as_they_are() {
        let mut input = ControllerState::RELEASED;
        input.primary_button = true;
        input.trigger = 0.75;
        input.stick_y = -0.5;

        assert_eq!(number_from(Source::Primary, &input), 1.0);
        assert_eq!(number_from(Source::Secondary, &input), 0.0);
        assert_eq!(number_from(Source::Trigger, &input), 0.75);
        assert_eq!(number_from(Source::StickY, &input), -0.5);
        assert_eq!(number_from(Source::Pose, &input), 0.0);
    }

    #[test]
    fn a_binding_gets_a_name_a_person_can_read() {
        assert_eq!(
            readable_name("/user/hand/left/input/squeeze/value"),
            "Left Hand squeeze"
        );
        assert_eq!(
            readable_name("/user/hand/right/output/haptic"),
            "Right Hand haptic"
        );
        assert_eq!(readable_name("/user/head"), "/user/head");
    }

    #[test]
    fn the_tracker_profile_is_never_chosen_for_the_hands() {
        let only_trackers = [suggestion_for(TRACKER_PROFILE)];
        let trackers_first = [
            suggestion_for(TRACKER_PROFILE),
            suggestion_for("/interaction_profiles/valve/index_controller"),
        ];

        assert_eq!(choose_profile(&only_trackers), None);
        assert_eq!(
            choose_profile(&trackers_first).unwrap().profile,
            "/interaction_profiles/valve/index_controller"
        );
    }

    #[test]
    fn tracker_poses_come_from_the_tracker_profile() {
        let mut trackers = suggestion_for(TRACKER_PROFILE);
        trackers.tracker_poses.push(TrackerBinding {
            action: 7,
            role: yume_common::TrackerRole::Waist,
            path: String::from("/user/vive_tracker_htcx/role/waist/input/grip/pose"),
        });
        let suggestions = [suggestion_for(TOUCH_PROFILE), trackers.clone()];

        assert_eq!(tracker_poses_in(&suggestions), trackers.tracker_poses);
        assert!(tracker_poses_in(&suggestions[..1]).is_empty());
    }
}
