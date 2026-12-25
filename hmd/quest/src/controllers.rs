//! The two controllers: where they are, where they point, and which buttons you press.

use crate::hmd::place_of;
use glam::Mat4;
use openxr as xr;

const HANDS: [&str; 2] = ["/user/hand/left", "/user/hand/right"];

pub struct Controllers {
    actions: xr::ActionSet,
    aim: xr::Action<xr::Posef>,
    grip: xr::Action<xr::Posef>,
    trigger: xr::Action<bool>,
    side_button: xr::Action<bool>,
    stick: xr::Action<f32>,
    menu_button: xr::Action<bool>,
    hands: Vec<Hand>,
}

struct Hand {
    path: xr::Path,
    aim_space: xr::Space,
    grip_space: xr::Space,
}

/// What one controller does right now.
pub struct Pointer {
    /// 0 is left, 1 is right.
    pub hand: usize,
    /// It points straight ahead from here.
    pub aim: Mat4,
    /// The middle of your fist around it.
    pub grip: Mat4,
    pub trigger_is_held: bool,
    pub trigger_just_pulled: bool,
    pub side_button_is_held: bool,
    pub side_button_just_pressed: bool,
    /// How far the thumbstick is pushed away from you. Less than 0 is towards you.
    pub stick: f32,
}

impl Controllers {
    pub fn new(
        instance: &xr::Instance,
        session: &xr::Session<xr::OpenGlEs>,
    ) -> xr::Result<Controllers> {
        let both_hands = [
            instance.string_to_path(HANDS[0])?,
            instance.string_to_path(HANDS[1])?,
        ];
        let actions = instance.create_action_set("menu", "Menu", 0)?;
        let aim = actions.create_action("aim", "Point", &both_hands)?;
        let grip = actions.create_action("grip", "Hold", &both_hands)?;
        let trigger = actions.create_action("press", "Press", &both_hands)?;
        let side_button = actions.create_action("grab", "Move the window", &both_hands)?;
        let stick = actions.create_action("push", "Push or pull the window", &both_hands)?;
        let menu_button = actions.create_action("open_menu", "Open the menu", &[])?;

        let mut bindings = vec![xr::Binding::new(
            &menu_button,
            instance.string_to_path("/user/hand/left/input/menu/click")?,
        )];
        for hand in HANDS {
            let aim_path = instance.string_to_path(&format!("{hand}/input/aim/pose"))?;
            let grip_path = instance.string_to_path(&format!("{hand}/input/grip/pose"))?;
            let trigger_path = instance.string_to_path(&format!("{hand}/input/trigger/value"))?;
            let side_path = instance.string_to_path(&format!("{hand}/input/squeeze/value"))?;
            let stick_path = instance.string_to_path(&format!("{hand}/input/thumbstick/y"))?;
            bindings.push(xr::Binding::new(&aim, aim_path));
            bindings.push(xr::Binding::new(&grip, grip_path));
            bindings.push(xr::Binding::new(&trigger, trigger_path));
            bindings.push(xr::Binding::new(&side_button, side_path));
            bindings.push(xr::Binding::new(&stick, stick_path));
        }
        let quest_controllers =
            instance.string_to_path("/interaction_profiles/oculus/touch_controller")?;
        instance.suggest_interaction_profile_bindings(quest_controllers, &bindings)?;
        session.attach_action_sets(&[&actions])?;

        let mut hands = Vec::new();
        for path in both_hands {
            hands.push(Hand {
                path,
                aim_space: aim.create_space(session, path, xr::Posef::IDENTITY)?,
                grip_space: grip.create_space(session, path, xr::Posef::IDENTITY)?,
            });
        }
        Ok(Controllers {
            actions,
            aim,
            grip,
            trigger,
            side_button,
            stick,
            menu_button,
            hands,
        })
    }

    /// Asks the HMD for news. The other functions read what this found.
    pub fn update(&self, session: &xr::Session<xr::OpenGlEs>) -> xr::Result<()> {
        session.sync_actions(&[xr::ActiveActionSet::new(&self.actions)])
    }

    /// Leaves out a controller that is off or out of sight.
    pub fn pointers(
        &self,
        session: &xr::Session<xr::OpenGlEs>,
        room: &xr::Space,
        time: xr::Time,
    ) -> xr::Result<Vec<Pointer>> {
        let mut pointers = Vec::new();
        for (index, hand) in self.hands.iter().enumerate() {
            if !self.aim.is_active(session, hand.path)?
                || !self.grip.is_active(session, hand.path)?
            {
                continue;
            }
            let aim = find_place(&hand.aim_space, room, time)?;
            let grip = find_place(&hand.grip_space, room, time)?;
            let (Some(aim), Some(grip)) = (aim, grip) else {
                continue;
            };
            let trigger = self.trigger.state(session, hand.path)?;
            let side_button = self.side_button.state(session, hand.path)?;
            pointers.push(Pointer {
                hand: index,
                aim,
                grip,
                trigger_is_held: trigger.current_state,
                trigger_just_pulled: trigger.changed_since_last_sync && trigger.current_state,
                side_button_is_held: side_button.current_state,
                side_button_just_pressed: side_button.changed_since_last_sync
                    && side_button.current_state,
                stick: self.stick.state(session, hand.path)?.current_state,
            });
        }
        Ok(pointers)
    }

    pub fn menu_button_is_held(&self, session: &xr::Session<xr::OpenGlEs>) -> xr::Result<bool> {
        let button = self.menu_button.state(session, xr::Path::NULL)?;
        Ok(button.current_state)
    }
}

fn find_place(space: &xr::Space, room: &xr::Space, time: xr::Time) -> xr::Result<Option<Mat4>> {
    let location = space.locate(room, time)?;
    let known = xr::SpaceLocationFlags::ORIENTATION_VALID | xr::SpaceLocationFlags::POSITION_VALID;
    let is_known = location.location_flags.contains(known);
    Ok(is_known.then(|| place_of(location.pose)))
}
