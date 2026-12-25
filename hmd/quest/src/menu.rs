//! Which screen the menu shows, and what its buttons do.

use std::time::{Duration, Instant};

// Examples, until the app finds PCs and talks to them.
const WIFI: &str = "Home Wi-Fi";
const PC: &str = "desktop";
const OTHER_PC: &str = "your PC";
const PIN: &str = "4072";
const TIME_TO_TYPE_THE_PIN: Duration = Duration::from_secs(6);
const TIME_TO_CONNECT: Duration = Duration::from_secs(2);

const HOLD_TO_OPEN: Duration = Duration::from_millis(500);

enum Screen {
    ChoosePc,
    Pin,
    Connecting,
    Connected,
    CantReach,
}

pub struct Menu {
    screen: Screen,
    shown_since: Instant,
    pc: &'static str,
    is_open: bool,
    button_held_since: Option<Instant>,
    hold_is_done: bool,
}

impl Menu {
    pub fn new() -> Menu {
        Menu {
            screen: Screen::ChoosePc,
            shown_since: Instant::now(),
            pc: PC,
            is_open: true,
            button_held_since: None,
            hold_is_done: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// The names are the ids in the screen files.
    pub fn press(&mut self, button: &str) {
        match button {
            "connect" => self.show(Screen::Pin),
            "other-computer" => {
                self.pc = OTHER_PC;
                self.show(Screen::Pin);
            }
            "leave" => {
                self.pc = PC;
                self.show(Screen::ChoosePc);
            }
            "back-to-game" => self.is_open = false,
            _ => {}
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

    /// Plays the PC's part for now. No PC ever answers "Other computer".
    pub fn play_the_pc(&mut self) {
        let waited = self.shown_since.elapsed();
        match self.screen {
            Screen::Pin if waited >= TIME_TO_TYPE_THE_PIN => {
                if self.pc == PC {
                    self.show(Screen::Connecting);
                } else {
                    self.show(Screen::CantReach);
                }
            }
            Screen::Connecting if waited >= TIME_TO_CONNECT => self.show(Screen::Connected),
            _ => {}
        }
    }

    pub fn svg(&self) -> String {
        let screen = match self.screen {
            Screen::ChoosePc => include_str!("screens/choose_pc.svg"),
            Screen::Pin => include_str!("screens/pin.svg"),
            Screen::Connecting => include_str!("screens/connecting.svg"),
            Screen::Connected => include_str!("screens/connected.svg"),
            Screen::CantReach => include_str!("screens/cant_reach.svg"),
        };
        include_str!("screens/window.svg")
            .replace("{screen}", screen)
            .replace("{wifi}", WIFI)
            .replace("{pc}", self.pc)
            .replace("{pin}", PIN)
            .replace("{version}", env!("CARGO_PKG_VERSION"))
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.shown_since = Instant::now();
    }
}
