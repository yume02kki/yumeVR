use crate::look;
use crate::screens;
use crate::server_thread::{Command, SharedWithWindow, locked};
use eframe::egui::{self, Ui, ViewportCommand, vec2};
use std::time::{Duration, Instant};
use yume_server::Report;

const REDRAW_INTERVAL: Duration = Duration::from_millis(200);
const MIC_CHECK_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Status,
    PairTracker,
}

pub struct Shown {
    pub report: Option<Report>,
    pub problem: Option<String>,
    pub mic_is_heard: bool,
    pub pc_address: String,
    pub pin_typed: String,
}

const PIN_LENGTH: usize = 4;

pub enum Wish {
    Nothing,
    OpenMenu,
    CloseMenu,
    Show(Screen),
    Minimise,
    Exit,
    DragWindow,
    Tell(Command),
}

pub struct App {
    shared: SharedWithWindow,
    screen: Screen,
    menu_is_open: bool,
    height: f32,
    mic_pieces_at_last_check: u64,
    last_mic_check: Instant,
    mic_is_heard: bool,
    pc_address: String,
    pin_typed: String,
}

impl App {
    pub fn new(shared: SharedWithWindow) -> App {
        App {
            shared,
            screen: Screen::Status,
            menu_is_open: false,
            height: look::STATUS_HEIGHT,
            mic_pieces_at_last_check: 0,
            last_mic_check: Instant::now(),
            mic_is_heard: false,
            pc_address: screens::pc_address(),
            pin_typed: String::new(),
        }
    }

    fn what_to_show(&mut self) -> Shown {
        let (report, problem) = {
            let shared = locked(&self.shared);
            (shared.report.clone(), shared.problem.clone())
        };
        if let Some(report) = &report
            && self.last_mic_check.elapsed() >= MIC_CHECK_INTERVAL
        {
            let mic_pieces = report.status.sound.mic_pieces_received;
            self.mic_is_heard = mic_pieces > self.mic_pieces_at_last_check;
            self.mic_pieces_at_last_check = mic_pieces;
            self.last_mic_check = Instant::now();
        }
        Shown {
            report,
            problem,
            mic_is_heard: self.mic_is_heard,
            pc_address: self.pc_address.clone(),
            pin_typed: self.pin_typed.clone(),
        }
    }

    fn read_the_pin(&mut self, ui: &Ui, shown: &Shown) {
        let waiting_for_a_pin = match &shown.report {
            Some(report) => report.pairing.waiting_for_a_pin,
            None => false,
        };
        if !waiting_for_a_pin {
            self.pin_typed.clear();
            return;
        }
        for event in ui.input(|input| input.events.clone()) {
            match event {
                egui::Event::Text(typed) => self.add_digits(&typed),
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    self.pin_typed.pop();
                }
                _ => {}
            }
        }
        if self.pin_typed.len() == PIN_LENGTH {
            let pin = std::mem::take(&mut self.pin_typed);
            locked(&self.shared).commands.push(Command::TypePin(pin));
        }
    }

    fn add_digits(&mut self, typed: &str) {
        for letter in typed.chars() {
            if letter.is_ascii_digit() && self.pin_typed.len() < PIN_LENGTH {
                self.pin_typed.push(letter);
            }
        }
    }

    fn grant(&mut self, wish: Wish, ui: &Ui) {
        match wish {
            Wish::Nothing => {}
            Wish::OpenMenu => self.menu_is_open = true,
            Wish::CloseMenu => self.menu_is_open = false,
            Wish::Show(screen) => {
                self.screen = screen;
                self.menu_is_open = false;
            }
            Wish::Minimise => ui.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Wish::Exit => ui.send_viewport_cmd(ViewportCommand::Close),
            Wish::DragWindow => ui.send_viewport_cmd(ViewportCommand::StartDrag),
            Wish::Tell(command) => locked(&self.shared).commands.push(command),
        }
    }

    fn fit_the_window(&mut self, ui: &Ui) {
        let tall = self.menu_is_open || self.screen == Screen::PairTracker;
        let wanted = match tall {
            true => look::TALL_HEIGHT,
            false => look::STATUS_HEIGHT,
        };
        if wanted != self.height {
            self.height = wanted;
            ui.send_viewport_cmd(ViewportCommand::InnerSize(vec2(look::WIDTH, wanted)));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let shown = self.what_to_show();
        self.read_the_pin(ui, &shown);
        screens::background(ui);
        let mut wish = screens::title_bar(ui, self.menu_is_open);
        let from_the_screen = match self.screen {
            Screen::Status => screens::status(ui, &shown, self.height),
            Screen::PairTracker => screens::pair_tracker(ui, self.height),
        };
        if let Wish::Nothing = wish {
            wish = from_the_screen;
        }
        if self.menu_is_open {
            let from_the_menu = screens::menu(ui, &shown);
            if !matches!(from_the_menu, Wish::Nothing) {
                wish = from_the_menu;
            }
        }
        self.grant(wish, ui);
        self.fit_the_window(ui);
        ui.request_repaint_after(REDRAW_INTERVAL);
    }
}
