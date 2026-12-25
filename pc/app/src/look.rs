use eframe::egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const WIDTH: f32 = 480.0;
pub const STATUS_HEIGHT: f32 = 270.0;
pub const TALL_HEIGHT: f32 = 400.0;
pub const SIDE: f32 = 20.0;

pub const PAGE: Color32 = Color32::from_rgb(0x09, 0x09, 0x0b);
pub const MENU: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x20);
pub const TEXT: Color32 = Color32::from_rgb(0xf1, 0xf2, 0xf5);
pub const SECOND_TEXT: Color32 = Color32::from_rgb(0xaa, 0xad, 0xb8);
pub const MUTED_TEXT: Color32 = Color32::from_rgb(0x78, 0x7c, 0x8a);
pub const BLUE: Color32 = Color32::from_rgb(0x4d, 0xa3, 0xff);
pub const INK_ON_BLUE: Color32 = Color32::from_rgb(0x06, 0x10, 0x1f);
pub const DONE: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
pub const STRONG_LINE: Color32 = Color32::from_rgb(0x29, 0x29, 0x2b);
pub const POINTED_AT: Color32 = Color32::from_rgb(0x22, 0x22, 0x24);
pub const MENU_POINTED_AT: Color32 = Color32::from_rgb(0x32, 0x32, 0x36);

const SEMIBOLD: &str = "semibold";

pub fn install_fonts(context: &Context) {
    let regular = include_bytes!("../fonts/Nunito-Regular.ttf");
    let semibold = include_bytes!("../fonts/Nunito-SemiBold.ttf");
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        String::from("regular"),
        Arc::new(FontData::from_static(regular)),
    );
    fonts.font_data.insert(
        String::from(SEMIBOLD),
        Arc::new(FontData::from_static(semibold)),
    );
    let only_regular = vec![String::from("regular")];
    fonts
        .families
        .insert(FontFamily::Proportional, only_regular.clone());
    fonts.families.insert(FontFamily::Monospace, only_regular);
    fonts.families.insert(
        FontFamily::Name(SEMIBOLD.into()),
        vec![String::from(SEMIBOLD)],
    );
    context.set_fonts(fonts);
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
