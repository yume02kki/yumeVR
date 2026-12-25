use eframe::egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const WIDTH: f32 = 480.0;
pub const HEIGHT: f32 = 264.0;
pub const TOP_LINE: f32 = 2.0;
pub const TOP_BAR: f32 = 40.0;
pub const SIDE: f32 = 12.0;

pub const WINDOW: Color32 = Color32::from_rgb(0x15, 0x16, 0x1d);
pub const PANEL: Color32 = Color32::from_rgb(0x25, 0x28, 0x37);
pub const BUTTON_QUIET: Color32 = Color32::from_rgb(0x3a, 0x3f, 0x58);
pub const BUTTON_QUIET_LIT: Color32 = Color32::from_rgb(0x4a, 0x50, 0x70);
pub const ACCENT: Color32 = Color32::from_rgb(0xae, 0xbc, 0xff);
pub const ACCENT_LIT: Color32 = Color32::from_rgb(0xbd, 0xcc, 0xff);
pub const INK: Color32 = Color32::from_rgb(0x17, 0x1a, 0x2b);
pub const INK_LIT: Color32 = Color32::from_rgb(0x30, 0x35, 0x4f);
pub const TEXT: Color32 = Color32::from_rgb(0xf3, 0xf1, 0xea);
pub const TEXT_CAPTION: Color32 = Color32::from_rgb(0xc3, 0xc6, 0xd4);
pub const TEXT_LINE: Color32 = Color32::from_rgb(0xb9, 0xbc, 0xcb);
pub const TEXT_VERSION: Color32 = Color32::from_rgb(0x9a, 0x9e, 0xb0);

const REGULAR: &str = "regular";
const MEDIUM: &str = "medium";
const BOLD: &str = "bold";
const ICONS_OUTLINED: &str = "icons outlined";
const ICONS_FILLED: &str = "icons filled";

pub fn install_fonts(context: &Context) {
    let files: [(&str, &'static [u8]); 5] = [
        (REGULAR, include_bytes!("../fonts/Figtree-Regular.ttf")),
        (MEDIUM, include_bytes!("../fonts/Figtree-Medium.ttf")),
        (BOLD, include_bytes!("../fonts/Figtree-Bold.ttf")),
        (
            ICONS_OUTLINED,
            include_bytes!("../fonts/MaterialSymbols-Outlined.ttf"),
        ),
        (
            ICONS_FILLED,
            include_bytes!("../fonts/MaterialSymbols-Filled.ttf"),
        ),
    ];
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in files {
        fonts
            .font_data
            .insert(String::from(name), Arc::new(FontData::from_static(bytes)));
        fonts
            .families
            .insert(FontFamily::Name(name.into()), vec![String::from(name)]);
    }
    let only_regular = vec![String::from(REGULAR)];
    fonts
        .families
        .insert(FontFamily::Proportional, only_regular.clone());
    fonts.families.insert(FontFamily::Monospace, only_regular);
    context.set_fonts(fonts);
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(REGULAR.into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn icons_outlined(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS_OUTLINED.into()))
}

pub fn icons_filled(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS_FILLED.into()))
}
