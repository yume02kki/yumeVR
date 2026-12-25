use crate::eye::{Eye, field_of_view};

/// The size a game draws one eye at, and the size that eye has in the video. The video has
/// fewer pixels, so the picture is squeezed into it: the middle keeps every pixel, and the edges,
/// which the lenses blur anyway, lose some.
pub const DRAWN_EYE_WIDTH: u32 = 2560;
pub const DRAWN_EYE_HEIGHT: u32 = 2688;
pub const SENT_EYE_WIDTH: u32 = 1832;
pub const SENT_EYE_HEIGHT: u32 = 1920;

/// The part of the picture around straight ahead that keeps every pixel: half of it each way.
const MIDDLE: f32 = 0.5;
/// How much bigger the middle is in the video than it would be without squeezing. This is the
/// drawn size divided by the sent size, so one drawn pixel is one sent pixel there.
const MIDDLE_SCALE: f32 = 1.4;

/// How one direction of an eye's picture, across or down, is squeezed. Places run from 0 at one
/// edge to 1 at the other. The picture is cut in three: an edge, the middle, and the other edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Squeeze {
    /// How long the first edge is, before squeezing.
    pub first_edge: f32,
    /// How long the middle is, before squeezing.
    pub middle: f32,
    pub middle_scale: f32,
    pub edge_scale: f32,
}

impl Squeeze {
    /// Nothing is squeezed.
    pub const NONE: Squeeze = Squeeze {
        first_edge: 0.0,
        middle: 1.0,
        middle_scale: 1.0,
        edge_scale: 1.0,
    };

    /// `straight_ahead` is where the eye looks straight ahead, from 0 to 1.
    pub fn around(straight_ahead: f32) -> Squeeze {
        Squeeze {
            first_edge: straight_ahead - MIDDLE / 2.0,
            middle: MIDDLE,
            middle_scale: MIDDLE_SCALE,
            // The edges share what the middle leaves of the video.
            edge_scale: (1.0 - MIDDLE * MIDDLE_SCALE) / (1.0 - MIDDLE),
        }
    }

    /// Where a place in the drawn picture lands in the video.
    pub fn squeezed(&self, place: f32) -> f32 {
        let middle_end = self.first_edge + self.middle;
        if place < self.first_edge {
            return place * self.edge_scale;
        }
        let first_edge = self.first_edge * self.edge_scale;
        if place < middle_end {
            return first_edge + (place - self.first_edge) * self.middle_scale;
        }
        first_edge + self.middle * self.middle_scale + (place - middle_end) * self.edge_scale
    }

    /// Where a place in the video comes from in the drawn picture.
    pub fn unsqueezed(&self, place: f32) -> f32 {
        let first_edge = self.first_edge * self.edge_scale;
        let middle_end = first_edge + self.middle * self.middle_scale;
        if place < first_edge {
            return place / self.edge_scale;
        }
        if place < middle_end {
            return self.first_edge + (place - first_edge) / self.middle_scale;
        }
        self.first_edge + self.middle + (place - middle_end) / self.edge_scale
    }

    /// The four numbers the shaders on both sides take.
    pub fn numbers(&self) -> [f32; 4] {
        [
            self.first_edge,
            self.middle,
            self.middle_scale,
            self.edge_scale,
        ]
    }
}

/// How an eye's picture is squeezed across and down. The middle sits where the eye looks
/// straight ahead, which is not the middle of the picture: an eye sees further outwards than
/// towards the nose, and further down than up.
pub fn squeeze_for(eye: Eye) -> (Squeeze, Squeeze) {
    let sees = field_of_view(eye);
    let (left, right) = (f32::tan(-sees.left), f32::tan(sees.right));
    let (up, down) = (f32::tan(sees.up), f32::tan(-sees.down));
    let across = Squeeze::around(left / (left + right));
    let down = Squeeze::around(up / (up + down));
    (across, down)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn the_edges_of_the_picture_stay_the_edges() {
        for eye in [Eye::Left, Eye::Right] {
            let (across, down) = squeeze_for(eye);
            for squeeze in [across, down] {
                assert!(close(squeeze.squeezed(0.0), 0.0));
                assert!(close(squeeze.squeezed(1.0), 1.0));
            }
        }
    }

    #[test]
    fn unsqueezing_gives_back_the_place() {
        let (across, _) = squeeze_for(Eye::Left);
        for step in 0..=100 {
            let place = step as f32 / 100.0;
            assert!(close(across.unsqueezed(across.squeezed(place)), place));
        }
    }

    #[test]
    fn the_middle_gets_more_of_the_video_than_the_edges() {
        let (across, _) = squeeze_for(Eye::Left);
        let middle = across.first_edge + across.middle / 2.0;

        let in_the_middle = across.squeezed(middle + 0.01) - across.squeezed(middle);
        let at_the_edge = across.squeezed(0.01) - across.squeezed(0.0);

        assert!(close(in_the_middle, 0.014));
        assert!(close(at_the_edge, 0.006));
    }

    #[test]
    fn the_middle_is_around_straight_ahead_and_inside_the_picture() {
        let (left_across, left_down) = squeeze_for(Eye::Left);
        let (right_across, right_down) = squeeze_for(Eye::Right);

        assert!(left_across.first_edge > right_across.first_edge);
        assert!(close(
            left_across.first_edge + right_across.first_edge + 0.5,
            1.0
        ));
        assert_eq!(left_down, right_down);
        for squeeze in [left_across, right_across, left_down] {
            assert!(squeeze.first_edge > 0.0 && squeeze.first_edge + squeeze.middle < 1.0);
        }
    }

    #[test]
    fn a_drawn_pixel_in_the_middle_is_one_sent_pixel() {
        let drawn_for_one_sent = DRAWN_EYE_HEIGHT as f32 / SENT_EYE_HEIGHT as f32;

        assert!(close(drawn_for_one_sent, MIDDLE_SCALE));
        assert!((DRAWN_EYE_WIDTH as f32 / SENT_EYE_WIDTH as f32 - MIDDLE_SCALE).abs() < 0.01);
    }

    #[test]
    fn none_changes_nothing() {
        assert!(close(Squeeze::NONE.squeezed(0.3), 0.3));
        assert!(close(Squeeze::NONE.unsqueezed(0.8), 0.8));
    }
}
