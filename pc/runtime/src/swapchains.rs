use crate::runtime::{MAX_SWAPCHAIN_HEIGHT, MAX_SWAPCHAIN_WIDTH};
use openxr_sys as xr;
use std::collections::VecDeque;
use yume_common::Eye;
use yume_ipc::{LayerAlpha, SeenBy};

pub const IMAGE_COUNT: u32 = 3;
pub const MOST_LAYERS_IN_AN_IMAGE: u32 = 2;
pub const RGBA_SRGB: i64 = 43;
pub const BGRA_SRGB: i64 = 50;
pub const FORMATS: [i64; 2] = [RGBA_SRGB, BGRA_SRGB];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwapchainRequest {
    pub format: i64,
    pub width: u32,
    pub height: u32,
    pub sample_count: u32,
    pub face_count: u32,
    pub array_size: u32,
    pub mip_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerView {
    pub swapchain: u64,
    pub layer: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExtraPlace {
    WholeEye(Eye),
    Quad {
        space: u64,
        pose: xr::Posef,
        width: f32,
        height: f32,
        seen_by: SeenBy,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtraLayer {
    pub view: LayerView,
    pub alpha: LayerAlpha,
    pub place: ExtraPlace,
}

pub struct Swapchain {
    pub handle: u64,
    pub format: i64,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    next_image: u32,
    acquired: VecDeque<u32>,
    waited: bool,
    last_released: Option<u32>,
}

pub fn check_request(request: &SwapchainRequest) -> Result<(), xr::Result> {
    if !FORMATS.contains(&request.format) {
        return Err(xr::Result::ERROR_SWAPCHAIN_FORMAT_UNSUPPORTED);
    }
    if request.width == 0 || request.height == 0 {
        return Err(xr::Result::ERROR_VALIDATION_FAILURE);
    }
    if request.width > MAX_SWAPCHAIN_WIDTH || request.height > MAX_SWAPCHAIN_HEIGHT {
        return Err(xr::Result::ERROR_SIZE_INSUFFICIENT);
    }
    let plain_images =
        request.sample_count == 1 && request.face_count == 1 && request.mip_count == 1;
    let few_layers = request.array_size >= 1 && request.array_size <= MOST_LAYERS_IN_AN_IMAGE;
    if !plain_images || !few_layers {
        return Err(xr::Result::ERROR_FEATURE_UNSUPPORTED);
    }
    Ok(())
}

impl Swapchain {
    pub fn new(handle: u64, request: &SwapchainRequest) -> Swapchain {
        Swapchain {
            handle,
            format: request.format,
            width: request.width,
            height: request.height,
            layers: request.array_size,
            next_image: 0,
            acquired: VecDeque::new(),
            waited: false,
            last_released: None,
        }
    }

    pub fn acquire(&mut self) -> Result<u32, xr::Result> {
        if self.acquired.len() as u32 == IMAGE_COUNT {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        }
        let image = self.next_image;
        self.next_image = (image + 1) % IMAGE_COUNT;
        self.acquired.push_back(image);
        Ok(image)
    }

    pub fn wait(&mut self) -> Result<u32, xr::Result> {
        if self.waited {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        }
        let Some(image) = self.acquired.front() else {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        };
        self.waited = true;
        Ok(*image)
    }

    pub fn release(&mut self) -> Result<u32, xr::Result> {
        if !self.waited {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        }
        let Some(image) = self.acquired.pop_front() else {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        };
        self.waited = false;
        self.last_released = Some(image);
        Ok(image)
    }

    pub fn last_released(&self) -> Option<u32> {
        self.last_released
    }

    pub fn check_layer_view(&self, view: &LayerView) -> Result<(), xr::Result> {
        if self.last_released.is_none() {
            return Err(xr::Result::ERROR_LAYER_INVALID);
        }
        let starts_inside = view.x >= 0 && view.y >= 0;
        let has_a_size = view.width > 0 && view.height > 0;
        let right = view.x as i64 + view.width as i64;
        let bottom = view.y as i64 + view.height as i64;
        let ends_inside = right <= self.width as i64 && bottom <= self.height as i64;
        if !starts_inside || !has_a_size || !ends_inside {
            return Err(xr::Result::ERROR_SWAPCHAIN_RECT_INVALID);
        }
        if view.layer >= self.layers {
            return Err(xr::Result::ERROR_VALIDATION_FAILURE);
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod test_requests {
    use super::*;

    pub const EYE_SIZED: SwapchainRequest = SwapchainRequest {
        format: RGBA_SRGB,
        width: 1832,
        height: 1920,
        sample_count: 1,
        face_count: 1,
        array_size: 1,
        mip_count: 1,
    };

    pub fn whole_image_of(swapchain: u64) -> LayerView {
        LayerView {
            swapchain,
            layer: 0,
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_requests::*;
    use super::*;

    fn swapchain() -> Swapchain {
        Swapchain::new(1, &EYE_SIZED)
    }

    fn drawn_once() -> Swapchain {
        let mut swapchain = swapchain();
        swapchain.acquire().unwrap();
        swapchain.wait().unwrap();
        swapchain.release().unwrap();
        swapchain
    }

    #[test]
    fn an_eye_sized_picture_in_a_listed_format_is_accepted() {
        assert_eq!(check_request(&EYE_SIZED), Ok(()));
        let mut other_format = EYE_SIZED;
        other_format.format = BGRA_SRGB;
        assert_eq!(check_request(&other_format), Ok(()));
    }

    #[test]
    fn a_format_that_is_not_listed_is_refused() {
        let mut request = EYE_SIZED;
        request.format = 126;

        assert_eq!(
            check_request(&request),
            Err(xr::Result::ERROR_SWAPCHAIN_FORMAT_UNSUPPORTED)
        );
    }

    #[test]
    fn a_picture_needs_a_size_within_the_limits() {
        let mut empty = EYE_SIZED;
        empty.width = 0;
        let mut too_tall = EYE_SIZED;
        too_tall.height = MAX_SWAPCHAIN_HEIGHT + 1;

        assert_eq!(
            check_request(&empty),
            Err(xr::Result::ERROR_VALIDATION_FAILURE)
        );
        assert_eq!(
            check_request(&too_tall),
            Err(xr::Result::ERROR_SIZE_INSUFFICIENT)
        );
    }

    #[test]
    fn layers_samples_and_small_copies_are_not_built() {
        let mut multisampled = EYE_SIZED;
        multisampled.sample_count = 4;
        let mut many_layers = EYE_SIZED;
        many_layers.array_size = 3;
        let mut with_small_copies = EYE_SIZED;
        with_small_copies.mip_count = 3;

        for request in [multisampled, many_layers, with_small_copies] {
            assert_eq!(
                check_request(&request),
                Err(xr::Result::ERROR_FEATURE_UNSUPPORTED)
            );
        }
    }

    #[test]
    fn images_are_handed_out_in_a_circle() {
        let mut swapchain = swapchain();
        let mut images = Vec::new();

        for _ in 0..IMAGE_COUNT + 1 {
            images.push(swapchain.acquire().unwrap());
            swapchain.wait().unwrap();
            swapchain.release().unwrap();
        }

        assert_eq!(images, [0, 1, 2, 0]);
    }

    #[test]
    fn an_image_is_acquired_then_waited_for_then_released() {
        let mut swapchain = swapchain();

        assert_eq!(swapchain.wait(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));
        assert_eq!(
            swapchain.release(),
            Err(xr::Result::ERROR_CALL_ORDER_INVALID)
        );

        swapchain.acquire().unwrap();

        assert_eq!(
            swapchain.release(),
            Err(xr::Result::ERROR_CALL_ORDER_INVALID)
        );
        assert_eq!(swapchain.wait(), Ok(0));
        assert_eq!(swapchain.wait(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));
        assert_eq!(swapchain.release(), Ok(0));
    }

    #[test]
    fn no_more_images_can_be_acquired_than_exist() {
        let mut swapchain = swapchain();
        for _ in 0..IMAGE_COUNT {
            swapchain.acquire().unwrap();
        }

        assert_eq!(
            swapchain.acquire(),
            Err(xr::Result::ERROR_CALL_ORDER_INVALID)
        );
    }

    #[test]
    fn images_are_released_in_the_order_they_were_acquired() {
        let mut swapchain = swapchain();
        swapchain.acquire().unwrap();
        swapchain.acquire().unwrap();

        swapchain.wait().unwrap();
        swapchain.release().unwrap();
        assert_eq!(swapchain.last_released, Some(0));

        swapchain.wait().unwrap();
        swapchain.release().unwrap();
        assert_eq!(swapchain.last_released, Some(1));
    }

    #[test]
    fn a_layer_needs_a_released_image() {
        let mut swapchain = swapchain();
        let view = whole_image_of(1);

        assert_eq!(
            swapchain.check_layer_view(&view),
            Err(xr::Result::ERROR_LAYER_INVALID)
        );

        swapchain.acquire().unwrap();
        swapchain.wait().unwrap();
        swapchain.release().unwrap();

        assert_eq!(swapchain.check_layer_view(&view), Ok(()));
    }

    #[test]
    fn a_layer_must_stay_inside_the_image() {
        let swapchain = drawn_once();
        let mut too_wide = whole_image_of(1);
        too_wide.x = 1;
        let mut starts_outside = whole_image_of(1);
        starts_outside.y = -1;
        let mut empty = whole_image_of(1);
        empty.height = 0;

        for view in [too_wide, starts_outside, empty] {
            assert_eq!(
                swapchain.check_layer_view(&view),
                Err(xr::Result::ERROR_SWAPCHAIN_RECT_INVALID)
            );
        }
    }
}
