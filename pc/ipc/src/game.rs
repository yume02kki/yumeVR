use std::os::fd::OwnedFd;
use yume_common::Pose;

pub const MOST_IMAGES_IN_A_SWAPCHAIN: usize = 8;
pub const MOST_VIEWS_IN_A_FRAME: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapchainInfo {
    pub handle: u64,
    pub width: u32,
    pub height: u32,
    pub vulkan_format: u32,
    pub memory_size: u64,
    pub memory_type: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameView {
    pub swapchain: u64,
    pub image: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameFrame {
    pub head: Option<Pose>,
    pub views: Vec<FrameView>,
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
    GameLeft {
        game: u64,
    },
}
