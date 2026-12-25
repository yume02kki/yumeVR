use crate::lines::{Device, Said, Update, read_line, update_lines};
use crate::process::Process;
use std::path::{Path, PathBuf};
use yume_common::Pose;

pub const SILENCE_LIMIT_NANOS: u64 = 1_000_000_000;
pub const MOST_LINES: usize = 4;
pub const MOST_BUTTONS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginState {
    Off,
    Running,
    NotAnswering,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub lines: Vec<String>,
    pub buttons: Vec<String>,
}

pub struct Plugin {
    pub name: String,
    program: PathBuf,
    process: Option<Process>,
    stopped: bool,
    waiting_since: Option<u64>,
    space: Pose,
    devices: [Pose; Device::ALL.len()],
    page: Page,
    next_page: Option<Page>,
    pressed: Vec<usize>,
}

impl Plugin {
    pub fn new(program: &Path) -> Plugin {
        let name = match program.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => String::from("plugin"),
        };
        Plugin {
            name,
            program: program.to_path_buf(),
            process: None,
            stopped: false,
            waiting_since: None,
            space: Pose::IDENTITY,
            devices: [Pose::IDENTITY; Device::ALL.len()],
            page: Page::default(),
            next_page: None,
            pressed: Vec::new(),
        }
    }

    pub fn switch_on(&mut self) {
        self.switch_off();
        match Process::start(&self.program) {
            Ok(process) => self.process = Some(process),
            Err(error) => {
                println!("the plugin {} did not start: {error}", self.name);
                self.stopped = true;
            }
        }
    }

    pub fn switch_off(&mut self) {
        self.process = None;
        self.stopped = false;
        self.forget_what_it_said();
    }

    fn forget_what_it_said(&mut self) {
        self.waiting_since = None;
        self.space = Pose::IDENTITY;
        self.devices = [Pose::IDENTITY; Device::ALL.len()];
        self.page = Page::default();
        self.next_page = None;
        self.pressed.clear();
    }

    pub fn state(&self, now_nanos: u64) -> PluginState {
        if self.stopped {
            return PluginState::Stopped;
        }
        if self.process.is_none() {
            return PluginState::Off;
        }
        match self.waiting_since {
            Some(since) if now_nanos.saturating_sub(since) > SILENCE_LIMIT_NANOS => {
                PluginState::NotAnswering
            }
            _ => PluginState::Running,
        }
    }

    pub fn press(&mut self, button: usize) {
        if button < self.page.buttons.len() {
            self.pressed.push(button);
        }
    }

    pub fn tell(&mut self, update: &Update, now_nanos: u64) {
        let Some(process) = &self.process else {
            return;
        };
        process.tell(update_lines(update, &self.pressed));
        self.pressed.clear();
        if self.waiting_since.is_none() {
            self.waiting_since = Some(now_nanos);
        }
    }

    pub fn listen(&mut self) {
        let Some(process) = &self.process else {
            return;
        };
        let heard = process.heard();
        for line in &heard.lines {
            if let Some(said) = read_line(line) {
                self.take_in(said);
            }
        }
        if heard.it_is_gone {
            println!("the plugin {} stopped", self.name);
            self.process = None;
            self.stopped = true;
            self.forget_what_it_said();
        }
    }

    fn take_in(&mut self, said: Said) {
        match said {
            Said::Space(change) => self.space = change,
            Said::Device(device, change) => self.devices[device.index()] = change,
            Said::Page => self.next_page = Some(Page::default()),
            Said::Line(text) => {
                if let Some(page) = &mut self.next_page
                    && page.lines.len() < MOST_LINES
                {
                    page.lines.push(text);
                }
            }
            Said::Button(text) => {
                if let Some(page) = &mut self.next_page
                    && page.buttons.len() < MOST_BUTTONS
                {
                    page.buttons.push(text);
                }
            }
            Said::Done => {
                self.waiting_since = None;
                if let Some(page) = self.next_page.take() {
                    self.page = page;
                }
            }
        }
    }

    pub fn space(&self) -> Pose {
        self.space
    }

    pub fn device(&self, device: Device) -> Pose {
        self.devices[device.index()]
    }

    pub fn page(&self) -> &Page {
        &self.page
    }
}
