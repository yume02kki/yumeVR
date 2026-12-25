use crate::canvas::{Canvas, Color};
use fontdue::{Font, FontSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

pub struct Fonts {
    regular: Font,
    semibold: Font,
    bold: Font,
}

const CAPITAL_HEIGHT: f32 = 0.7;

fn font_from(bytes: &[u8]) -> Font {
    Font::from_bytes(bytes, FontSettings::default()).expect("the font files are part of the build")
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            regular: font_from(include_bytes!("../../app/fonts/Figtree-Regular.ttf")),
            semibold: font_from(include_bytes!("../../app/fonts/Figtree-SemiBold.ttf")),
            bold: font_from(include_bytes!("../../app/fonts/Figtree-Bold.ttf")),
        }
    }

    fn font(&self, weight: Weight) -> &Font {
        match weight {
            Weight::Regular => &self.regular,
            Weight::SemiBold => &self.semibold,
            Weight::Bold => &self.bold,
        }
    }

    pub fn width_of(&self, words: &str, weight: Weight, size: f32) -> f32 {
        let font = self.font(weight);
        let mut width = 0.0;
        let mut before = None;
        for letter in words.chars() {
            if let Some(before) = before {
                width += font.horizontal_kern(before, letter, size).unwrap_or(0.0);
            }
            width += font.metrics(letter, size).advance_width;
            before = Some(letter);
        }
        width
    }

    pub fn draw(&self, canvas: &mut Canvas, words: &str, style: Style, left: f32, middle_y: f32) {
        let font = self.font(style.weight);
        let baseline = (middle_y + style.size * CAPITAL_HEIGHT / 2.0).round();
        let mut pen = left;
        let mut before = None;
        for letter in words.chars() {
            if let Some(before) = before {
                pen += font
                    .horizontal_kern(before, letter, style.size)
                    .unwrap_or(0.0);
            }
            let (metrics, coverage) = font.rasterize(letter, style.size);
            let glyph_left = pen.round() as i32 + metrics.xmin;
            let glyph_top = baseline as i32 - metrics.ymin - metrics.height as i32;
            for row in 0..metrics.height {
                for column in 0..metrics.width {
                    let share = coverage[row * metrics.width + column] as f32 / 255.0;
                    let x = glyph_left + column as i32;
                    let y = glyph_top + row as i32;
                    canvas.mix(x, y, style.color, share);
                }
            }
            pen += metrics.advance_width;
            before = Some(letter);
        }
    }

    pub fn draw_in_the_middle(
        &self,
        canvas: &mut Canvas,
        words: &str,
        style: Style,
        middle_x: f32,
        middle_y: f32,
    ) {
        let width = self.width_of(words, style.weight, style.size);
        self.draw(canvas, words, style, middle_x - width / 2.0, middle_y);
    }

    pub fn draw_ending_at(
        &self,
        canvas: &mut Canvas,
        words: &str,
        style: Style,
        right: f32,
        middle_y: f32,
    ) {
        let width = self.width_of(words, style.weight, style.size);
        self.draw(canvas, words, style, right - width, middle_y);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub weight: Weight,
    pub size: f32,
    pub color: Color,
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::rgb(255, 255, 255);
    const STYLE: Style = Style {
        weight: Weight::Bold,
        size: 40.0,
        color: WHITE,
    };

    #[test]
    fn longer_words_are_wider() {
        let fonts = Fonts::new();

        let short = fonts.width_of("Menu", Weight::Bold, 40.0);
        let long = fonts.width_of("Menu menu", Weight::Bold, 40.0);

        assert!(short > 40.0);
        assert!(long > short * 2.0);
    }

    #[test]
    fn drawn_words_color_pixels_near_the_asked_place() {
        let fonts = Fonts::new();
        let mut canvas = Canvas::new(200, 100);

        fonts.draw(&mut canvas, "H", STYLE, 20.0, 50.0);

        let mut colored = Vec::new();
        for y in 0..100 {
            for x in 0..200 {
                if canvas.pixel(x, y)[3] > 128 {
                    colored.push((x, y));
                }
            }
        }
        assert!(!colored.is_empty());
        assert!(colored.iter().all(|(x, _)| (18..60).contains(x)));
        assert!(colored.iter().all(|(_, y)| (30..70).contains(y)));
    }

    #[test]
    fn words_in_the_middle_are_as_far_from_both_sides() {
        let fonts = Fonts::new();
        let mut canvas = Canvas::new(300, 100);

        fonts.draw_in_the_middle(&mut canvas, "HHH", STYLE, 150.0, 50.0);

        let mut leftmost = 300;
        let mut rightmost = 0;
        for y in 0..100 {
            for x in 0..300 {
                if canvas.pixel(x, y)[3] > 128 {
                    leftmost = leftmost.min(x);
                    rightmost = rightmost.max(x);
                }
            }
        }
        let left_room = leftmost as i32;
        let right_room = 299 - rightmost as i32;
        assert!((left_room - right_room).abs() <= 3);
    }
}
