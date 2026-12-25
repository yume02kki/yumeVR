use crate::test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use yume_common::Pose;
use yume_compositor::{Compositor, SourceImages, SourceView, SwapchainKey};
use yume_ipc::{GameEvent, GameFrame};
use yume_video::Picture;

pub struct Games {
    compositor: Option<Compositor>,
    newest: Option<NewestFrame>,
}

struct NewestFrame {
    game: u64,
    frame: GameFrame,
}

pub struct GamePicture {
    pub picture: Picture,
    pub head: Option<Pose>,
}

impl Games {
    pub fn new(compositor: Option<Compositor>) -> Games {
        Games {
            compositor,
            newest: None,
        }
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

    pub fn picture(&mut self) -> Option<GamePicture> {
        let compositor = self.compositor.as_mut()?;
        let newest = self.newest.as_ref()?;
        let mut views = Vec::new();
        for view in &newest.frame.views {
            views.push(SourceView {
                swapchain: SwapchainKey {
                    game: newest.game,
                    handle: view.swapchain,
                },
                image: view.image,
                x: view.x,
                y: view.y,
                width: view.width,
                height: view.height,
            });
        }
        let head = newest.frame.head;
        let merged = compositor.merge(&views);
        let rgb = match merged {
            Ok(rgb) => rgb,
            Err(error) => {
                println!("could not merge the game's picture: {error:?}");
                self.newest = None;
                return None;
            }
        };
        let picture = Picture::new(PICTURE_WIDTH, PICTURE_HEIGHT, rgb).ok()?;
        Some(GamePicture { picture, head })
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

#[cfg(test)]
mod tests {
    use super::*;
    use yume_ipc::FrameView;

    fn frame_from(game: u64, swapchain: u64) -> GameEvent {
        let view = FrameView {
            swapchain,
            image: 0,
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
        assert!(games.picture().is_none());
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
