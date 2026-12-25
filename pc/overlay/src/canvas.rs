#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Color {
        Color { red, green, blue }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn middle_x(&self) -> f32 {
        self.left + self.width / 2.0
    }

    pub fn middle_y(&self) -> f32 {
        self.top + self.height / 2.0
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        let across = x >= self.left && x < self.left + self.width;
        let down = y >= self.top && y < self.top + self.height;
        across && down
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Canvas {
        Canvas {
            width,
            height,
            rgba: vec![0; width * height * 4],
        }
    }

    pub fn mix(&mut self, x: i32, y: i32, color: Color, share: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let start = (y as usize * self.width + x as usize) * 4;
        let share = share.clamp(0.0, 1.0);
        let new = [color.red, color.green, color.blue, 255];
        for (channel, new_value) in new.into_iter().enumerate() {
            let old_value = self.rgba[start + channel] as f32;
            let mixed = old_value + (new_value as f32 - old_value) * share;
            self.rgba[start + channel] = mixed.round() as u8;
        }
    }

    pub fn fill(&mut self, area: Area, color: Color) {
        let right = (area.left + area.width).round() as i32;
        let bottom = (area.top + area.height).round() as i32;
        for y in area.top.round() as i32..bottom {
            for x in area.left.round() as i32..right {
                self.mix(x, y, color, 1.0);
            }
        }
    }

    pub fn fill_circle(&mut self, middle_x: f32, middle_y: f32, radius: f32, color: Color) {
        let reach = radius.ceil() as i32 + 1;
        for y in middle_y as i32 - reach..=middle_y as i32 + reach {
            for x in middle_x as i32 - reach..=middle_x as i32 + reach {
                let across = x as f32 + 0.5 - middle_x;
                let down = y as f32 + 0.5 - middle_y;
                let from_middle = (across * across + down * down).sqrt();
                self.mix(x, y, color, radius + 0.5 - from_middle);
            }
        }
    }

    pub fn round_the_corners(&mut self, radius: f32) {
        let (width, height) = (self.width as f32, self.height as f32);
        for y in 0..self.height {
            for x in 0..self.width {
                let across = x as f32 + 0.5;
                let down = y as f32 + 0.5;
                let near_x = across.min(width - across);
                let near_y = down.min(height - down);
                if near_x >= radius || near_y >= radius {
                    continue;
                }
                let from_middle = ((radius - near_x).powi(2) + (radius - near_y).powi(2)).sqrt();
                let kept = (radius + 0.5 - from_middle).clamp(0.0, 1.0);
                let alpha = &mut self.rgba[(y * self.width + x) * 4 + 3];
                *alpha = (*alpha as f32 * kept).round() as u8;
            }
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let start = (y * self.width + x) * 4;
        [
            self.rgba[start],
            self.rgba[start + 1],
            self.rgba[start + 2],
            self.rgba[start + 3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(255, 0, 0);

    #[test]
    fn a_new_canvas_is_see_through() {
        let canvas = Canvas::new(4, 3);

        assert_eq!(canvas.rgba.len(), 48);
        assert_eq!(canvas.pixel(2, 1), [0, 0, 0, 0]);
    }

    #[test]
    fn filling_colors_only_the_area() {
        let mut canvas = Canvas::new(8, 8);
        let area = Area {
            left: 2.0,
            top: 3.0,
            width: 2.0,
            height: 1.0,
        };

        canvas.fill(area, RED);

        assert_eq!(canvas.pixel(2, 3), [255, 0, 0, 255]);
        assert_eq!(canvas.pixel(3, 3), [255, 0, 0, 255]);
        assert_eq!(canvas.pixel(4, 3), [0, 0, 0, 0]);
        assert_eq!(canvas.pixel(2, 4), [0, 0, 0, 0]);
    }

    #[test]
    fn filling_past_the_edge_does_not_panic() {
        let mut canvas = Canvas::new(4, 4);
        let area = Area {
            left: -5.0,
            top: 2.0,
            width: 50.0,
            height: 50.0,
        };

        canvas.fill(area, RED);

        assert_eq!(canvas.pixel(3, 3), [255, 0, 0, 255]);
    }

    #[test]
    fn rounded_corners_are_see_through_and_the_middle_stays() {
        let mut canvas = Canvas::new(40, 40);
        let whole = Area {
            left: 0.0,
            top: 0.0,
            width: 40.0,
            height: 40.0,
        };
        canvas.fill(whole, RED);

        canvas.round_the_corners(10.0);

        assert_eq!(canvas.pixel(0, 0)[3], 0);
        assert_eq!(canvas.pixel(39, 39)[3], 0);
        assert_eq!(canvas.pixel(20, 0)[3], 255);
        assert_eq!(canvas.pixel(20, 20)[3], 255);
    }

    #[test]
    fn an_area_holds_its_left_top_but_not_its_right_bottom() {
        let area = Area {
            left: 10.0,
            top: 10.0,
            width: 5.0,
            height: 5.0,
        };

        assert!(area.holds(10.0, 10.0));
        assert!(!area.holds(15.0, 12.0));
        assert!(!area.holds(12.0, 15.0));
    }
}
