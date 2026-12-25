use crate::draw::text_in_the_middle;
use crate::look;
use eframe::egui::{Color32, Pos2, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Hmd,
    Controller,
    Tracker,
    Menu,
    Minimise,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    Outlined,
    Filled,
}

fn letter(which: Icon) -> char {
    match which {
        Icon::Hmd => '\u{f4c5}',
        Icon::Controller => '\u{f135}',
        Icon::Tracker => '\u{e39e}',
        Icon::Menu => '\u{e5d2}',
        Icon::Minimise => '\u{e15b}',
        Icon::Close => '\u{e5cd}',
    }
}

pub fn icon(ui: &Ui, which: Icon, drawn: Drawn, middle: Pos2, size: f32, color: Color32) {
    let font = match drawn {
        Drawn::Outlined => look::icons_outlined(size),
        Drawn::Filled => look::icons_filled(size),
    };
    text_in_the_middle(ui, middle, &letter(which).to_string(), font, color);
}
