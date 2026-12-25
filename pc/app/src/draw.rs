use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Ui};

pub fn text(ui: &Ui, left_top: Pos2, words: &str, font: FontId, color: Color32) -> Rect {
    ui.painter()
        .text(left_top, Align2::LEFT_TOP, words, font, color)
}

pub fn text_ending_at(ui: &Ui, right_top: Pos2, words: &str, font: FontId, color: Color32) -> Rect {
    ui.painter()
        .text(right_top, Align2::RIGHT_TOP, words, font, color)
}

pub fn text_in_the_middle(ui: &Ui, middle: Pos2, words: &str, font: FontId, color: Color32) {
    ui.painter()
        .text(middle, Align2::CENTER_CENTER, words, font, color);
}

pub fn clickable(ui: &Ui, area: Rect, name: &str) -> Response {
    ui.interact(area, ui.scope_id().with(name), Sense::click())
}
