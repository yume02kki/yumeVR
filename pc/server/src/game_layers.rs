use yume_common::{Eye, Pose, Position, Rotation, field_of_view};
use yume_compositor::{GameLayer, LayerBlend, SourceView, SwapchainKey};
use yume_ipc::{FrameLayer, FrameView, LayerAlpha, LayerPlace, SeenBy};
use yume_overlay::Matrix;

const NEAREST_DRAWN: f32 = 0.05;
const EYES: [Eye; 2] = [Eye::Left, Eye::Right];

pub fn source_view(game: u64, view: &FrameView) -> SourceView {
    SourceView {
        swapchain: SwapchainKey {
            game,
            handle: view.swapchain,
        },
        image: view.image,
        layer: view.layer,
        x: view.x,
        y: view.y,
        width: view.width,
        height: view.height,
    }
}

/// `eye_distance` is how far apart the eyes are, in metres.
pub fn layers_for_each_eye(
    game: u64,
    layers: &[FrameLayer],
    eye_distance: f32,
) -> [Vec<GameLayer>; 2] {
    let mut eyes = [Vec::new(), Vec::new()];
    for layer in layers {
        for (index, eye) in EYES.iter().enumerate() {
            let Some(picture_from_quad) = picture_from_quad(layer.place, *eye, eye_distance) else {
                continue;
            };
            eyes[index].push(GameLayer {
                source: source_view(game, &layer.view),
                picture_from_quad: picture_from_quad.as_numbers(),
                blend: blend_of(layer.alpha),
            });
        }
    }
    eyes
}

fn blend_of(alpha: LayerAlpha) -> LayerBlend {
    match alpha {
        LayerAlpha::Opaque => LayerBlend::Opaque,
        LayerAlpha::Premultiplied => LayerBlend::Premultiplied,
        LayerAlpha::Straight => LayerBlend::Straight,
    }
}

fn picture_from_quad(place: LayerPlace, eye: Eye, eye_distance: f32) -> Option<Matrix> {
    match place {
        LayerPlace::WholeEye(shown_to) => {
            if shown_to != eye {
                return None;
            }
            Some(Matrix::stretch(2.0, -2.0))
        }
        LayerPlace::Quad {
            seen_from_the_head,
            width,
            height,
            seen_by,
        } => {
            if seen_by != SeenBy::BothEyes && seen_by != SeenBy::OneEye(eye) {
                return None;
            }
            let lens = Matrix::eye_picture(field_of_view(eye), NEAREST_DRAWN);
            let eye_from_head = Matrix::from_pose(eye_in_the_head(eye, eye_distance).backwards());
            let head_from_quad =
                Matrix::from_pose(seen_from_the_head).after(Matrix::stretch(width, height));
            Some(lens.after(eye_from_head).after(head_from_quad))
        }
    }
}

fn eye_in_the_head(eye: Eye, eye_distance: f32) -> Pose {
    let sideways = match eye {
        Eye::Left => -eye_distance / 2.0,
        Eye::Right => eye_distance / 2.0,
    };
    Pose {
        position: Position {
            x: sideways,
            y: 0.0,
            z: 0.0,
        },
        rotation: Rotation::NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::EYE_DISTANCE;

    const VIEW: FrameView = FrameView {
        swapchain: 7,
        image: 1,
        layer: 0,
        x: 0,
        y: 0,
        width: 64,
        height: 32,
    };

    fn sign(z: f32, seen_by: SeenBy) -> FrameLayer {
        let mut seen_from_the_head = Pose::IDENTITY;
        seen_from_the_head.position.z = z;
        FrameLayer {
            view: VIEW,
            alpha: LayerAlpha::Straight,
            place: LayerPlace::Quad {
                seen_from_the_head,
                width: 1.0,
                height: 0.5,
                seen_by,
            },
        }
    }

    fn on_the_picture(layer: &GameLayer, corner: [f32; 4]) -> (f32, f32) {
        let mut columns = [[0.0; 4]; 4];
        for (index, column) in columns.iter_mut().enumerate() {
            column.copy_from_slice(&layer.picture_from_quad[index * 4..index * 4 + 4]);
        }
        let placed = Matrix { columns }.place(corner);
        (placed[0] / placed[3], placed[1] / placed[3])
    }

    #[test]
    fn a_second_picture_fills_only_its_own_eye() {
        let layer = FrameLayer {
            view: VIEW,
            alpha: LayerAlpha::Premultiplied,
            place: LayerPlace::WholeEye(Eye::Right),
        };

        let [left, right] = layers_for_each_eye(3, &[layer], EYE_DISTANCE);

        assert!(left.is_empty());
        assert_eq!(right.len(), 1);
        assert_eq!(
            right[0].source.swapchain,
            SwapchainKey { game: 3, handle: 7 }
        );
        assert_eq!(right[0].blend, LayerBlend::Premultiplied);
        let top_left = on_the_picture(&right[0], [-0.5, 0.5, 0.0, 1.0]);
        let bottom_right = on_the_picture(&right[0], [0.5, -0.5, 0.0, 1.0]);
        assert_eq!(top_left, (-1.0, -1.0));
        assert_eq!(bottom_right, (1.0, 1.0));
    }

    #[test]
    fn a_sign_ahead_lands_towards_the_nose_in_both_eyes() {
        let [left, right] = layers_for_each_eye(1, &[sign(-2.0, SeenBy::BothEyes)], EYE_DISTANCE);

        let in_left = on_the_picture(&left[0], [0.0, 0.0, 0.0, 1.0]);
        let in_right = on_the_picture(&right[0], [0.0, 0.0, 0.0, 1.0]);
        let top = on_the_picture(&left[0], [0.0, 0.5, 0.0, 1.0]);

        assert!(in_left.0 > 0.2 && in_left.0 < 0.3);
        assert!(in_right.0 < -0.2 && in_right.0 > -0.3);
        assert_eq!(in_left.1, in_right.1);
        assert!(top.1 < in_left.1);
    }

    #[test]
    fn a_sign_for_one_eye_is_not_drawn_in_the_other() {
        let layers = [sign(-2.0, SeenBy::OneEye(Eye::Left))];

        let [left, right] = layers_for_each_eye(1, &layers, EYE_DISTANCE);

        assert_eq!(left.len(), 1);
        assert!(right.is_empty());
    }

    #[test]
    fn layers_keep_the_order_the_game_gave_them() {
        let layers = [sign(-2.0, SeenBy::BothEyes), sign(-1.0, SeenBy::BothEyes)];

        let [left, _] = layers_for_each_eye(1, &layers, EYE_DISTANCE);

        let far = on_the_picture(&left[0], [0.5, 0.0, 0.0, 1.0]);
        let near = on_the_picture(&left[1], [0.5, 0.0, 0.0, 1.0]);
        assert!(near.0 > far.0);
    }
}
