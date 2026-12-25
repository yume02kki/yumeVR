#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn area_for_view(view: u32, view_count: u32, frame_width: u32, frame_height: u32) -> Area {
    let width = frame_width / view_count;
    Area {
        x: view * width,
        y: 0,
        width,
        height: frame_height,
    }
}

pub fn is_inside(area: Area, image_width: u32, image_height: u32) -> bool {
    let right = area.x as u64 + area.width as u64;
    let bottom = area.y as u64 + area.height as u64;
    let has_a_size = area.width > 0 && area.height > 0;
    has_a_size && right <= image_width as u64 && bottom <= image_height as u64
}

pub fn without_alpha(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    let mut start = 0;
    while start + 4 <= rgba.len() {
        rgb.extend_from_slice(&rgba[start..start + 3]);
        start += 4;
    }
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_views_share_the_frame_left_and_right() {
        let left = area_for_view(0, 2, 640, 360);
        let right = area_for_view(1, 2, 640, 360);

        assert_eq!(
            left,
            Area {
                x: 0,
                y: 0,
                width: 320,
                height: 360
            }
        );
        assert_eq!(
            right,
            Area {
                x: 320,
                y: 0,
                width: 320,
                height: 360
            }
        );
    }

    #[test]
    fn one_view_fills_the_frame() {
        let only = area_for_view(0, 1, 640, 360);

        assert_eq!(
            only,
            Area {
                x: 0,
                y: 0,
                width: 640,
                height: 360
            }
        );
    }

    #[test]
    fn an_area_must_fit_in_its_image() {
        let whole = Area {
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        };
        let mut too_wide = whole;
        too_wide.x = 1;
        let mut empty = whole;
        empty.height = 0;
        let mut huge = whole;
        huge.x = u32::MAX;

        assert!(is_inside(whole, 1832, 1920));
        assert!(!is_inside(too_wide, 1832, 1920));
        assert!(!is_inside(empty, 1832, 1920));
        assert!(!is_inside(huge, 1832, 1920));
    }

    #[test]
    fn every_fourth_byte_is_dropped() {
        let rgba = [1, 2, 3, 255, 4, 5, 6, 255];

        assert_eq!(without_alpha(&rgba), [1, 2, 3, 4, 5, 6]);
    }
}
