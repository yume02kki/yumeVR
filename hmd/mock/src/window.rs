use crate::mock::Keys;
use minifb::{Key, ScaleMode, Window, WindowOptions};
use yume_video::Picture;

const WINDOW_WIDTH: usize = 1280;
const WINDOW_HEIGHT: usize = 720;
const AIM_STEP: f32 = 0.006;
const NO_PICTURE_SIDE: usize = 2;
const NO_PICTURE: [u32; NO_PICTURE_SIDE * NO_PICTURE_SIDE] = [0; NO_PICTURE_SIDE * NO_PICTURE_SIDE];

pub struct PictureWindow {
    window: Window,
    aim_to_the_left: f32,
    aim_up: f32,
}

impl PictureWindow {
    pub fn open() -> Result<PictureWindow, minifb::Error> {
        let options = WindowOptions {
            resize: true,
            scale_mode: ScaleMode::AspectRatioStretch,
            ..WindowOptions::default()
        };
        let mut window = Window::new("yume-mock", WINDOW_WIDTH, WINDOW_HEIGHT, options)?;
        window.set_target_fps(0);
        Ok(PictureWindow {
            window,
            aim_to_the_left: 0.0,
            aim_up: 0.0,
        })
    }

    pub fn wants_to_close(&self) -> bool {
        !self.window.is_open() || self.window.is_key_down(Key::Escape)
    }

    pub fn held_keys(&mut self) -> Keys {
        let steps = |more: Key, less: Key| {
            let more = self.window.is_key_down(more) as i32;
            let less = self.window.is_key_down(less) as i32;
            (more - less) as f32 * AIM_STEP
        };
        self.aim_to_the_left += steps(Key::Left, Key::Right);
        self.aim_up += steps(Key::Up, Key::Down);
        let pushed = |more: Key, less: Key| {
            let more = self.window.is_key_down(more) as i32;
            let less = self.window.is_key_down(less) as i32;
            (more - less) as f32
        };
        Keys {
            menu: self.window.is_key_down(Key::M),
            trigger: self.window.is_key_down(Key::Space),
            stick_click: self.window.is_key_down(Key::C),
            grip: self.window.is_key_down(Key::G),
            primary: self.window.is_key_down(Key::J),
            secondary: self.window.is_key_down(Key::K),
            walk_sideways: pushed(Key::D, Key::A),
            walk_forward: pushed(Key::W, Key::S),
            turn: pushed(Key::E, Key::Q),
            aim_to_the_left: self.aim_to_the_left,
            aim_up: self.aim_up,
        }
    }

    pub fn show(&mut self, picture: Option<&Picture>) -> Result<(), minifb::Error> {
        let Some(picture) = picture else {
            return self
                .window
                .update_with_buffer(&NO_PICTURE, NO_PICTURE_SIDE, NO_PICTURE_SIDE);
        };
        let pixels = picture_to_pixels(picture);
        self.window
            .update_with_buffer(&pixels, picture.width(), picture.height())
    }
}

pub fn picture_to_pixels(picture: &Picture) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(picture.width() * picture.height());
    for colour in picture.rgb().chunks_exact(3) {
        let red = u32::from(colour[0]);
        let green = u32::from(colour[1]);
        let blue = u32::from(colour[2]);
        pixels.push(red << 16 | green << 8 | blue);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pixel_becomes_one_number_with_red_highest() {
        let rgb = vec![
            0x11, 0x22, 0x33, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 1, 2, 3, 4,
            5, 6,
        ];
        let picture = Picture::new(4, 2, rgb).unwrap();

        let pixels = picture_to_pixels(&picture);

        assert_eq!(
            pixels,
            [
                0x112233, 0xFF0000, 0x00FF00, 0x0000FF, 0x000000, 0xFFFFFF, 0x010203, 0x040506
            ]
        );
    }

    #[test]
    fn there_is_one_number_for_every_pixel() {
        let picture = Picture::new(640, 360, vec![0; 640 * 360 * 3]).unwrap();

        assert_eq!(picture_to_pixels(&picture).len(), 640 * 360);
    }
}
