use std::os::fd::OwnedFd;
use yume_common::{ControllerState, EYE_DISTANCE, Eye, Pose, TrackerPoses};

pub const MOST_IMAGES_IN_A_SWAPCHAIN: usize = 8;
pub const MOST_VIEWS_IN_A_FRAME: usize = 2;
pub const MOST_EXTRA_LAYERS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand {
    pub pose: Option<Pose>,
    pub input: ControllerState,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tracking {
    pub head: Option<Pose>,
    pub left: Hand,
    pub right: Hand,
    pub trackers: TrackerPoses,
    /// How far apart the eyes are, in metres.
    pub eye_distance: f32,
    pub game_should_stop: bool,
}

impl Hand {
    pub const MISSING: Hand = Hand {
        pose: None,
        input: ControllerState::RELEASED,
    };
}

impl Tracking {
    pub const NOTHING: Tracking = Tracking::head_only(None);

    pub const fn head_only(head: Option<Pose>) -> Tracking {
        Tracking {
            head,
            left: Hand::MISSING,
            right: Hand::MISSING,
            trackers: TrackerPoses::NONE,
            eye_distance: EYE_DISTANCE,
            game_should_stop: false,
        }
    }

    pub fn hand(&self, side: Side) -> &Hand {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buzz {
    pub side: Side,
    pub strength: f32,
    pub length_millis: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapchainInfo {
    pub handle: u64,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub vulkan_format: u32,
    pub memory_size: u64,
    pub memory_type: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameView {
    pub swapchain: u64,
    pub image: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerAlpha {
    Opaque,
    Premultiplied,
    Straight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenBy {
    BothEyes,
    OneEye(Eye),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayerPlace {
    WholeEye(Eye),
    Quad {
        seen_from_the_head: Pose,
        width: f32,
        height: f32,
        seen_by: SeenBy,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameLayer {
    pub view: FrameView,
    pub alpha: LayerAlpha,
    pub place: LayerPlace,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameFrame {
    pub head: Option<Pose>,
    pub views: Vec<FrameView>,
    pub layers: Vec<FrameLayer>,
}

#[derive(Debug)]
pub enum GameEvent {
    SwapchainCreated {
        game: u64,
        info: SwapchainInfo,
        images: Vec<OwnedFd>,
    },
    SwapchainDestroyed {
        game: u64,
        handle: u64,
    },
    FrameEnded {
        game: u64,
        frame: GameFrame,
    },
    Vibration {
        game: u64,
        buzz: Buzz,
    },
    GameLeft {
        game: u64,
    },
}
