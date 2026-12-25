use crate::game_layers::{layers_for_each_eye, source_view};
use crate::test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use yume_common::{EYE_DISTANCE, Pose};
use yume_compositor::{
    Compositor, CompositorError, DrawnOnTop, OverlayQuad, SourceImages, SourceView, SwapchainKey,
};
use yume_ipc::{GameEvent, GameFrame};
use yume_video::Picture;

pub struct Games {
    compositor: Option<Compositor>,
    merges_for_the_encoder: bool,
    newest: Option<NewestFrame>,
    newest_is_new: bool,
    eye_distance: f32,
}

struct NewestFrame {
    game: u64,
    frame: GameFrame,
}

pub enum Merged {
    Bytes(Picture),
    OnTheCard,
}

pub struct GamePicture {
    pub merged: Merged,
}

impl Games {
    pub fn new(compositor: Option<Compositor>) -> Games {
        Games {
            compositor,
            merges_for_the_encoder: false,
            newest: None,
            eye_distance: EYE_DISTANCE,
            newest_is_new: false,
        }
    }

    pub fn for_the_encoder(compositor: Compositor) -> Games {
        Games {
            compositor: Some(compositor),
            merges_for_the_encoder: true,
            newest: None,
            eye_distance: EYE_DISTANCE,
            newest_is_new: false,
        }
    }

    pub fn stop_showing_games(&mut self) {
        self.compositor = None;
        self.newest = None;
    }

    pub fn is_showing_a_game(&self) -> bool {
        self.compositor.is_some() && self.newest.is_some()
    }

    pub fn has_a_new_frame(&self) -> bool {
        self.newest.is_some() && self.newest_is_new
    }

    pub fn handle(&mut self, event: GameEvent) {
        match event {
            GameEvent::SwapchainCreated { game, info, images } => {
                let key = SwapchainKey {
                    game,
                    handle: info.handle,
                };
                let source = SourceImages {
                    width: info.width,
                    height: info.height,
                    layers: info.layers,
                    vulkan_format: info.vulkan_format,
                    memory_size: info.memory_size,
                    memory_type: info.memory_type,
                    files: images,
                };
                self.add_swapchain(key, source);
            }
            GameEvent::SwapchainDestroyed { game, handle } => {
                self.stop_showing_swapchain(game, handle);
                if let Some(compositor) = &mut self.compositor {
                    compositor.remove_swapchain(SwapchainKey { game, handle });
                }
            }
            GameEvent::FrameEnded { game, frame } => {
                if frame.views.is_empty() && frame.layers.is_empty() {
                    self.stop_showing(game);
                } else {
                    self.newest = Some(NewestFrame { game, frame });
                    self.newest_is_new = true;
                }
            }
            GameEvent::Vibration { .. } => {}
            GameEvent::GameLeft { game } => {
                self.stop_showing(game);
                if let Some(compositor) = &mut self.compositor {
                    compositor.remove_game(game);
                }
            }
        }
    }

    pub fn newest_head(&self) -> Option<Pose> {
        self.newest.as_ref()?.frame.head
    }

    pub fn set_overlay_picture(&mut self, width: usize, height: usize, rgba: &[u8]) {
        let Some(compositor) = &mut self.compositor else {
            return;
        };
        if let Err(error) = compositor.set_overlay_picture(width as u32, height as u32, rgba) {
            println!("could not draw the menu: {error:?}");
        }
    }

    /// How far apart the eyes are, in metres. A game's sign in the room is placed with it.
    pub fn use_eye_distance(&mut self, eye_distance: f32) {
        self.eye_distance = eye_distance;
    }

    fn newest_views(&self) -> Vec<SourceView> {
        let Some(newest) = &self.newest else {
            return Vec::new();
        };
        let mut views = Vec::new();
        for view in &newest.frame.views {
            views.push(source_view(newest.game, view));
        }
        views
    }

    fn drawn_on_top(&self, menu: &[Vec<OverlayQuad>]) -> Vec<DrawnOnTop> {
        let mut layers = [Vec::new(), Vec::new()];
        if let Some(newest) = &self.newest {
            layers = layers_for_each_eye(newest.game, &newest.frame.layers, self.eye_distance);
        }
        let nothing_to_draw = menu.is_empty() && layers.iter().all(Vec::is_empty);
        if nothing_to_draw {
            return Vec::new();
        }
        let mut eyes = Vec::new();
        for (eye, layers) in layers.into_iter().enumerate() {
            let menu = menu.get(eye).cloned().unwrap_or_default();
            eyes.push(DrawnOnTop { layers, menu });
        }
        eyes
    }

    pub fn picture(&mut self, overlay: &[Vec<OverlayQuad>]) -> Option<GamePicture> {
        self.newest_is_new = false;
        if self.newest.is_none() && overlay.is_empty() {
            return None;
        }
        let views = self.newest_views();
        let on_top = self.drawn_on_top(overlay);
        let overlay = &on_top;
        let compositor = self.compositor.as_mut()?;
        let merged = if self.merges_for_the_encoder {
            match compositor.merge_for_the_encoder(&views, overlay) {
                Ok(()) => Some(Merged::OnTheCard),
                Err(error) => why_no_picture(error),
            }
        } else {
            match compositor.merge(&views, overlay) {
                Ok(rgb) => picture_from(rgb),
                Err(error) => why_no_picture(error),
            }
        };
        if merged.is_none() {
            self.newest = None;
        }
        Some(GamePicture { merged: merged? })
    }

    fn add_swapchain(&mut self, key: SwapchainKey, source: SourceImages) {
        let Some(compositor) = &mut self.compositor else {
            return;
        };
        if let Err(error) = compositor.add_swapchain(key, source) {
            println!("could not open a game's images: {error:?}");
        }
    }

    fn stop_showing(&mut self, game: u64) {
        if let Some(newest) = &self.newest
            && newest.game == game
        {
            self.newest = None;
        }
    }

    fn stop_showing_swapchain(&mut self, game: u64, handle: u64) {
        let Some(newest) = &self.newest else {
            return;
        };
        let frame = &newest.frame;
        let is_a_view = frame.views.iter().any(|view| view.swapchain == handle);
        let is_a_layer = frame
            .layers
            .iter()
            .any(|layer| layer.view.swapchain == handle);
        if newest.game == game && (is_a_view || is_a_layer) {
            self.newest = None;
        }
    }
}

fn picture_from(rgb: Vec<u8>) -> Option<Merged> {
    let picture = Picture::new(PICTURE_WIDTH, PICTURE_HEIGHT, rgb).ok()?;
    Some(Merged::Bytes(picture))
}

fn why_no_picture(error: CompositorError) -> Option<Merged> {
    println!("could not merge the game's picture: {error:?}");
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_ipc::FrameView;

    fn frame_from(game: u64, swapchain: u64) -> GameEvent {
        let view = FrameView {
            swapchain,
            image: 0,
            layer: 0,
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        };
        GameEvent::FrameEnded {
            game,
            frame: GameFrame {
                head: None,
                views: vec![view],
                layers: Vec::new(),
            },
        }
    }

    fn newest_game(games: &Games) -> Option<u64> {
        games.newest.as_ref().map(|newest| newest.game)
    }

    #[test]
    fn without_a_compositor_no_game_is_shown() {
        let mut games = Games::new(None);

        games.handle(frame_from(1, 7));

        assert!(!games.is_showing_a_game());
        assert!(games.picture(&[]).is_none());
    }

    #[test]
    fn the_newest_frame_is_the_one_kept() {
        let mut games = Games::new(None);

        games.handle(frame_from(1, 7));
        games.handle(frame_from(2, 7));

        assert_eq!(newest_game(&games), Some(2));
    }

    #[test]
    fn a_frame_is_new_until_a_picture_is_made_of_it() {
        let mut games = Games::new(None);
        assert!(!games.has_a_new_frame());

        games.handle(frame_from(1, 10));
        assert!(games.has_a_new_frame());

        games.picture(&[]);
        assert!(!games.has_a_new_frame());
    }

    #[test]
    fn a_game_that_leaves_is_no_longer_shown() {
        let mut games = Games::new(None);
        games.handle(frame_from(1, 7));

        games.handle(GameEvent::GameLeft { game: 2 });
        assert_eq!(newest_game(&games), Some(1));

        games.handle(GameEvent::GameLeft { game: 1 });
        assert_eq!(newest_game(&games), None);
    }

    #[test]
    fn a_frame_is_dropped_when_its_swapchain_is_destroyed() {
        let mut games = Games::new(None);
        games.handle(frame_from(1, 7));

        games.handle(GameEvent::SwapchainDestroyed { game: 1, handle: 8 });
        assert_eq!(newest_game(&games), Some(1));

        games.handle(GameEvent::SwapchainDestroyed { game: 1, handle: 7 });
        assert_eq!(newest_game(&games), None);
    }

    fn frame_with_only_a_layer(game: u64, swapchain: u64) -> GameEvent {
        let GameEvent::FrameEnded { mut frame, .. } = frame_from(game, swapchain) else {
            panic!("expected a frame");
        };
        let view = frame.views.remove(0);
        frame.layers.push(yume_ipc::FrameLayer {
            view,
            alpha: yume_ipc::LayerAlpha::Opaque,
            place: yume_ipc::LayerPlace::WholeEye(yume_common::Eye::Left),
        });
        GameEvent::FrameEnded { game, frame }
    }

    #[test]
    fn a_frame_with_only_extra_layers_is_still_shown() {
        let mut games = Games::new(None);

        games.handle(frame_with_only_a_layer(1, 7));

        assert_eq!(newest_game(&games), Some(1));
        let on_top = games.drawn_on_top(&[]);
        assert_eq!(on_top.len(), 2);
        assert_eq!(on_top[0].layers.len(), 1);
        assert!(on_top[1].layers.is_empty());
    }

    #[test]
    fn a_frame_is_dropped_when_the_swapchain_of_a_layer_is_destroyed() {
        let mut games = Games::new(None);
        games.handle(frame_with_only_a_layer(1, 7));

        games.handle(GameEvent::SwapchainDestroyed { game: 1, handle: 7 });

        assert_eq!(newest_game(&games), None);
    }

    #[test]
    fn nothing_is_drawn_on_top_without_layers_or_a_menu() {
        let mut games = Games::new(None);
        games.handle(frame_from(1, 7));

        assert!(games.drawn_on_top(&[]).is_empty());
    }

    #[test]
    fn a_frame_without_views_stops_showing_that_game() {
        let mut games = Games::new(None);
        games.handle(frame_from(1, 7));

        games.handle(GameEvent::FrameEnded {
            game: 1,
            frame: GameFrame {
                head: None,
                views: Vec::new(),
                layers: Vec::new(),
            },
        });

        assert_eq!(newest_game(&games), None);
    }
}
