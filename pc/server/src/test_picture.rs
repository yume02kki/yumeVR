use yume_common::{Eye, Pose, squeeze_for};
use yume_video::Picture;

pub const EYE_WIDTH: usize = 320;
pub const PICTURE_WIDTH: usize = EYE_WIDTH * 2;
pub const PICTURE_HEIGHT: usize = 360;

const SQUARE_SIZE: usize = 40;
const PIXELS_PER_METRE: f32 = 300.0;
const WHITE: [u8; 3] = [255, 255, 255];

pub fn test_picture(head: &Pose) -> Picture {
    let square_left = square_start(head.position.x, EYE_WIDTH);
    let square_top = square_start(head.position.z, PICTURE_HEIGHT);
    let columns = drawn_columns();
    let rows = drawn_rows();
    let mut rgb = Vec::with_capacity(PICTURE_WIDTH * PICTURE_HEIGHT * 3);
    for y in rows {
        for eye_x in &columns {
            let eye_x = *eye_x;
            let in_square = is_within(eye_x, square_left) && is_within(y, square_top);
            if in_square {
                rgb.extend_from_slice(&WHITE);
            } else {
                rgb.extend_from_slice(&background(eye_x, y));
            }
        }
    }
    Picture::new(PICTURE_WIDTH, PICTURE_HEIGHT, rgb).expect("the fixed size is valid")
}

/// The picture is squeezed like a game's, because the HMD unsqueezes every picture. These say
/// which column of an eye, as it would be drawn unsqueezed, each column of the picture shows.
fn drawn_columns() -> Vec<usize> {
    let mut columns = Vec::with_capacity(PICTURE_WIDTH);
    for eye in [Eye::Left, Eye::Right] {
        let (across, _) = squeeze_for(eye);
        for x in 0..EYE_WIDTH {
            let middle_of_the_pixel = (x as f32 + 0.5) / EYE_WIDTH as f32;
            columns.push((across.unsqueezed(middle_of_the_pixel) * EYE_WIDTH as f32) as usize);
        }
    }
    columns
}

fn drawn_rows() -> Vec<usize> {
    let (_, down) = squeeze_for(Eye::Left);
    let mut rows = Vec::with_capacity(PICTURE_HEIGHT);
    for y in 0..PICTURE_HEIGHT {
        let middle_of_the_pixel = (y as f32 + 0.5) / PICTURE_HEIGHT as f32;
        rows.push((down.unsqueezed(middle_of_the_pixel) * PICTURE_HEIGHT as f32) as usize);
    }
    rows
}

pub fn square_start(metres_from_centre: f32, side_length: usize) -> usize {
    let furthest = (side_length - SQUARE_SIZE) as f32;
    let start = furthest / 2.0 + metres_from_centre * PIXELS_PER_METRE;
    start.clamp(0.0, furthest) as usize
}

fn is_within(position: usize, square_start: usize) -> bool {
    position >= square_start && position < square_start + SQUARE_SIZE
}

fn background(eye_x: usize, y: usize) -> [u8; 3] {
    let red = (eye_x * 120 / EYE_WIDTH) as u8;
    let blue = (y * 120 / PICTURE_HEIGHT) as u8;
    [red, 40, blue]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour at a place given as it would be drawn unsqueezed. `x` counts over both eyes.
    fn pixel(picture: &Picture, x: usize, y: usize) -> [u8; 3] {
        let (eye, eye_start) = match x < EYE_WIDTH {
            true => (Eye::Left, 0),
            false => (Eye::Right, EYE_WIDTH),
        };
        let (across, down) = squeeze_for(eye);
        let drawn_x = ((x - eye_start) as f32 + 0.5) / EYE_WIDTH as f32;
        let drawn_y = (y as f32 + 0.5) / PICTURE_HEIGHT as f32;
        let x = eye_start + (across.squeezed(drawn_x) * EYE_WIDTH as f32) as usize;
        let y = (down.squeezed(drawn_y) * PICTURE_HEIGHT as f32) as usize;
        let start = (y * PICTURE_WIDTH + x) * 3;
        let rgb = picture.rgb();
        [rgb[start], rgb[start + 1], rgb[start + 2]]
    }

    fn head_at(x: f32, z: f32) -> Pose {
        let mut head = Pose::IDENTITY;
        head.position.x = x;
        head.position.z = z;
        head
    }

    #[test]
    fn the_picture_has_the_fixed_size() {
        let picture = test_picture(&Pose::IDENTITY);

        assert_eq!(picture.width(), 640);
        assert_eq!(picture.height(), 360);
    }

    #[test]
    fn a_centred_head_puts_the_square_in_the_middle_of_each_eye() {
        let picture = test_picture(&Pose::IDENTITY);

        assert_eq!(pixel(&picture, 160, 180), WHITE);
        assert_eq!(pixel(&picture, 320 + 160, 180), WHITE);
        assert_ne!(pixel(&picture, 10, 10), WHITE);
    }

    #[test]
    fn moving_the_head_right_moves_the_square_right() {
        let picture = test_picture(&head_at(0.3, 0.0));

        assert_eq!(pixel(&picture, 160 + 90, 180), WHITE);
        assert_ne!(pixel(&picture, 160, 180), WHITE);
    }

    #[test]
    fn moving_the_head_forward_moves_the_square_up() {
        let picture = test_picture(&head_at(0.0, -0.3));

        assert_eq!(pixel(&picture, 160, 180 - 90), WHITE);
        assert_ne!(pixel(&picture, 160, 180), WHITE);
    }

    #[test]
    fn a_head_far_away_keeps_the_square_inside_the_picture() {
        let picture = test_picture(&head_at(100.0, -100.0));

        assert_eq!(pixel(&picture, 319, 0), WHITE);
        assert_eq!(pixel(&picture, 639, 0), WHITE);
    }
}
