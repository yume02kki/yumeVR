use crate::look;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, pos2};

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

pub fn line_across(ui: &Ui, y: f32, color: Color32) {
    let left = pos2(look::SIDE, y);
    let right = pos2(look::WIDTH - look::SIDE, y);
    ui.painter()
        .line_segment([left, right], Stroke::new(1.0, color));
}

pub fn clickable(ui: &Ui, area: Rect, name: &str) -> Response {
    ui.interact(area, ui.scope_id().with(name), Sense::click())
}

pub fn outline(ui: &Ui, area: Rect, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    let corners = [
        area.left_top(),
        area.right_top(),
        area.right_bottom(),
        area.left_bottom(),
        area.left_top(),
    ];
    for pair in corners.windows(2) {
        ui.painter().line_segment([pair[0], pair[1]], stroke);
    }
}
