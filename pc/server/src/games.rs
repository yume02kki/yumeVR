use crate::test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use yume_common::Pose;
use yume_compositor::{
    Compositor, CompositorError, OverlayQuad, SourceImages, SourceView, SwapchainKey,
};
use yume_ipc::{GameEvent, GameFrame};
use yume_video::Picture;

pub struct Games {
    compositor: Option<Compositor>,
    merges_for_the_encoder: bool,
    newest: Option<NewestFrame>,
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
        }
    }

    pub fn for_the_encoder(compositor: Compositor) -> Games {
        Games {
            compositor: Some(compositor),
            merges_for_the_encoder: true,
            newest: None,
        }
    }

    pub fn stop_showing_games(&mut self) {
        self.compositor = None;
        self.newest = None;
    }

    pub fn is_showing_a_game(&self) -> bool {
        self.compositor.is_some() && self.newest.is_some()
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
                if frame.views.is_empty() {
                    self.stop_showing(game);
                } else {
                    self.newest = Some(NewestFrame { game, frame });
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

    fn newest_views(&self) -> Vec<SourceView> {
        let Some(newest) = &self.newest else {
            return Vec::new();
        };
        let mut views = Vec::new();
        for view in &newest.frame.views {
            views.push(SourceView {
                swapchain: SwapchainKey {
                    game: newest.game,
                    handle: view.swapchain,
                },
                image: view.image,
                layer: view.layer,
                x: view.x,
                y: view.y,
                width: view.width,
                height: view.height,
            });
        }
        views
    }

    pub fn picture(&mut self, overlay: &[Vec<OverlayQuad>]) -> Option<GamePicture> {
        if self.newest.is_none() && overlay.is_empty() {
            return None;
        }
        let views = self.newest_views();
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
        let uses_it = newest
            .frame
            .views
            .iter()
            .any(|view| view.swapchain == handle);
        if newest.game == game && uses_it {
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

    #[test]
    fn a_frame_without_views_stops_showing_that_game() {
        let mut games = Games::new(None);
        games.handle(frame_from(1, 7));

        games.handle(GameEvent::FrameEnded {
            game: 1,
            frame: GameFrame {
                head: None,
                views: Vec::new(),
            },
        });

        assert_eq!(newest_game(&games), None);
    }
}
