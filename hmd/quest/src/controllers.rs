//! The two controllers: where they point and which buttons you press.

use crate::hmd::place_of;
use glam::Mat4;
use openxr as xr;

const HANDS: [&str; 2] = ["/user/hand/left", "/user/hand/right"];

pub struct Controllers {
    actions: xr::ActionSet,
    aim: xr::Action<xr::Posef>,
    trigger: xr::Action<bool>,
    menu_button: xr::Action<bool>,
    hands: Vec<Hand>,
}

struct Hand {
    path: xr::Path,
    aim_space: xr::Space,
}

/// What one controller does right now.
pub struct Pointer {
    /// It points straight ahead from here.
    pub place: Mat4,
    pub trigger_just_pulled: bool,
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
        let trigger = actions.create_action("press", "Press", &both_hands)?;
        let menu_button = actions.create_action("open_menu", "Open the menu", &[])?;

        let mut bindings = vec![xr::Binding::new(
            &menu_button,
            instance.string_to_path("/user/hand/left/input/menu/click")?,
        )];
        for hand in HANDS {
            let aim_path = instance.string_to_path(&format!("{hand}/input/aim/pose"))?;
            let trigger_path = instance.string_to_path(&format!("{hand}/input/trigger/value"))?;
            bindings.push(xr::Binding::new(&aim, aim_path));
            bindings.push(xr::Binding::new(&trigger, trigger_path));
        }
        let quest_controllers =
            instance.string_to_path("/interaction_profiles/oculus/touch_controller")?;
        instance.suggest_interaction_profile_bindings(quest_controllers, &bindings)?;
        session.attach_action_sets(&[&actions])?;

        let mut hands = Vec::new();
        for path in both_hands {
            let aim_space = aim.create_space(session, path, xr::Posef::IDENTITY)?;
            hands.push(Hand { path, aim_space });
        }
        Ok(Controllers {
            actions,
            aim,
            trigger,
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
        for hand in &self.hands {
            let location = hand.aim_space.locate(room, time)?;
            let known =
                xr::SpaceLocationFlags::ORIENTATION_VALID | xr::SpaceLocationFlags::POSITION_VALID;
            let is_on = self.aim.is_active(session, hand.path)?;
            if !is_on || !location.location_flags.contains(known) {
                continue;
            }
            let trigger = self.trigger.state(session, hand.path)?;
            pointers.push(Pointer {
                place: place_of(location.pose),
                trigger_just_pulled: trigger.changed_since_last_sync && trigger.current_state,
            });
        }
        Ok(pointers)
    }

    pub fn menu_button_is_held(&self, session: &xr::Session<xr::OpenGlEs>) -> xr::Result<bool> {
        let button = self.menu_button.state(session, xr::Path::NULL)?;
        Ok(button.current_state)
    }
}
