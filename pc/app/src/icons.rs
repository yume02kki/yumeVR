use eframe::egui::{Color32, Pos2, Stroke, Ui, pos2};

const THICKNESS: f32 = 1.8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Headset,
    Controller,
    Tracker,
    Menu,
    Minimise,
    Close,
    Plus,
}

pub fn icon(ui: &Ui, which: Icon, middle: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(THICKNESS, color);
    let unit = size / 32.0;
    let at = |x: f32, y: f32| pos2(middle.x + (x - 16.0) * unit, middle.y + (y - 16.0) * unit);
    let lines = |points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            let from = at(pair[0].0, pair[0].1);
            let to = at(pair[1].0, pair[1].1);
            ui.painter().line_segment([from, to], stroke);
        }
    };
    match which {
        Icon::Headset => lines(&[
            (3.0, 11.0),
            (29.0, 11.0),
            (29.0, 23.0),
            (21.0, 23.0),
            (18.0, 19.0),
            (14.0, 19.0),
            (11.0, 23.0),
            (3.0, 23.0),
            (3.0, 11.0),
        ]),
        Icon::Controller => {
            ui.painter()
                .circle_stroke(at(16.0, 11.0), 7.0 * unit, stroke);
            ui.painter()
                .circle_stroke(at(16.0, 11.0), 2.0 * unit, stroke);
            lines(&[(13.0, 17.5), (11.0, 28.0), (17.0, 28.0), (19.0, 17.5)]);
        }
        Icon::Tracker => {
            lines(&[
                (16.0, 4.0),
                (25.0, 9.0),
                (25.0, 18.0),
                (16.0, 24.0),
                (7.0, 18.0),
                (7.0, 9.0),
                (16.0, 4.0),
            ]);
            ui.painter()
                .circle_stroke(at(16.0, 14.0), 3.0 * unit, stroke);
            lines(&[(12.0, 24.0), (12.0, 28.0), (20.0, 28.0), (20.0, 24.0)]);
        }
        Icon::Menu => {
            for y in [8.0, 16.0, 24.0] {
                lines(&[(4.0, y), (28.0, y)]);
            }
        }
        Icon::Minimise => lines(&[(6.0, 24.0), (26.0, 24.0)]),
        Icon::Close => {
            lines(&[(7.0, 7.0), (25.0, 25.0)]);
            lines(&[(25.0, 7.0), (7.0, 25.0)]);
        }
        Icon::Plus => {
            lines(&[(16.0, 6.0), (16.0, 26.0)]);
            lines(&[(6.0, 16.0), (26.0, 16.0)]);
        }
    }
}
