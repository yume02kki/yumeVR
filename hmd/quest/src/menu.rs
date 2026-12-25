//! Which screen the menu shows, and what its buttons ask for.

use crate::pc::{Numbers, PcStatus};
use std::time::{Duration, Instant};

const HOLD_TO_OPEN: Duration = Duration::from_millis(500);
const PC: &str = "your PC";

/// What a button asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Connect,
    ConnectToAnotherPc,
    Leave,
}

pub struct Menu {
    pc: PcStatus,
    numbers: Numbers,
    is_open: bool,
    button_held_since: Option<Instant>,
    hold_is_done: bool,
}

impl Menu {
    pub fn new() -> Menu {
        Menu {
            pc: PcStatus::NotAsked,
            numbers: Numbers::default(),
            is_open: true,
            button_held_since: None,
            hold_is_done: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// The names are the ids in the screen files.
    pub fn press(&mut self, button: &str) -> Option<Wish> {
        match button {
            "connect" => Some(Wish::Connect),
            "other-computer" => Some(Wish::ConnectToAnotherPc),
            "leave" => Some(Wish::Leave),
            "back-to-game" => {
                self.is_open = false;
                None
            }
            _ => None,
        }
    }

    /// Holding the controller's menu button opens the menu. True at the moment it does.
    pub fn update_menu_button(&mut self, is_held: bool) -> bool {
        if !is_held {
            self.button_held_since = None;
            self.hold_is_done = false;
            return false;
        }
        let since = self.button_held_since.get_or_insert_with(Instant::now);
        if self.hold_is_done || since.elapsed() < HOLD_TO_OPEN {
            return false;
        }
        self.hold_is_done = true;
        self.is_open = true;
        true
    }

    /// The menu comes back by itself when the PC is lost, so you are never left in the dark.
    pub fn show_the_pc(&mut self, pc: PcStatus, numbers: Numbers) {
        if pc != PcStatus::Connected && self.pc == PcStatus::Connected {
            self.is_open = true;
        }
        self.pc = pc;
        self.numbers = numbers;
    }

    pub fn svg(&self) -> String {
        let (screen, pin) = match self.pc {
            PcStatus::NotAsked => (include_str!("screens/choose_pc.svg"), String::new()),
            PcStatus::ShowingPin(pin) => (include_str!("screens/pin.svg"), pin.as_text()),
            PcStatus::Connecting => (include_str!("screens/connecting.svg"), String::new()),
            PcStatus::Connected => (include_str!("screens/connected.svg"), String::new()),
            PcStatus::CantReach => (include_str!("screens/cant_reach.svg"), String::new()),
        };
        let delay = match self.numbers.delay_millis {
            Some(millis) => format!("{millis} ms"),
            None => String::from("–"),
        };
        include_str!("screens/window.svg")
            .replace("{screen}", screen)
            .replace("{pc}", PC)
            .replace("{pin}", &pin)
            .replace("{frames}", &self.numbers.frames_a_second.to_string())
            .replace("{delay}", &delay)
            .replace("{round-trip}", &self.numbers.round_trip_millis.to_string())
            .replace("{version}", env!("CARGO_PKG_VERSION"))
    }
}
