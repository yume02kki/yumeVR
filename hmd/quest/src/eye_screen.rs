//! One eye: the images it draws into, and the camera that matches how that eye sees.

use crate::hmd::place_of;
use crate::scene::Scene;
use glam::camera::rh::proj::opengl::frustum;
use glam::{Mat4, Vec3};
use glow::HasContext;
use openxr as xr;
use std::error::Error;
use std::num::NonZeroU32;

const SAMPLES: i32 = 4;
const NEAREST_VISIBLE: f32 = 0.05;
const FARTHEST_VISIBLE: f32 = 100.0;

pub struct EyeScreen {
    swapchain: xr::Swapchain<xr::OpenGlEs>,
    images: Vec<u32>,
    /// We draw here, with several samples in every pixel, so edges come out smooth.
    canvas: glow::Framebuffer,
    /// This holds the image for OpenXR, with one color in every pixel.
    result: glow::Framebuffer,
    width: i32,
    height: i32,
}

impl EyeScreen {
    pub fn new(
        session: &xr::Session<xr::OpenGlEs>,
        gl: &glow::Context,
        width: u32,
        height: u32,
    ) -> Result<EyeScreen, Box<dyn Error>> {
        let swapchain = session.create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
            format: glow::SRGB8_ALPHA8,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 1,
            mip_count: 1,
        })?;
        let images = swapchain.enumerate_images()?;
        let (width, height) = (width as i32, height as i32);

        Ok(EyeScreen {
            swapchain,
            images,
            canvas: create_canvas(gl, width, height)?,
            result: unsafe { gl.create_framebuffer()? },
            width,
            height,
        })
    }

    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene, view: &xr::View) -> xr::Result<()> {
        let index = self.swapchain.acquire_image()?;
        self.swapchain.wait_image(xr::Duration::INFINITE)?;

        let image = NonZeroU32::new(self.images[index as usize]).map(glow::NativeTexture);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.canvas));
            gl.viewport(0, 0, self.width, self.height);
        }
        scene.draw(gl, &camera(view));
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.result));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                image,
                0,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.canvas));
            let (width, height) = (self.width, self.height);
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                0,
                0,
                width,
                height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
        }
        self.swapchain.release_image()
    }

    /// Tells OpenXR which image this eye drew, and from where.
    pub fn picture(&self, view: &xr::View) -> xr::CompositionLayerProjectionView<'_, xr::OpenGlEs> {
        let whole_image = xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: xr::Extent2Di {
                width: self.width,
                height: self.height,
            },
        };
        xr::CompositionLayerProjectionView::new()
            .pose(view.pose)
            .fov(view.fov)
            .sub_image(
                xr::SwapchainSubImage::new()
                    .swapchain(&self.swapchain)
                    .image_rect(whole_image),
            )
    }
}

/// How one eye sees the room.
pub struct Camera {
    /// Turns a point in the room into a point on the eye's screen.
    pub view: Mat4,
    pub position: Vec3,
}

fn create_canvas(gl: &glow::Context, width: i32, height: i32) -> Result<glow::Framebuffer, String> {
    unsafe {
        let canvas = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(canvas));
        for (place, format) in [
            (glow::COLOR_ATTACHMENT0, glow::SRGB8_ALPHA8),
            (glow::DEPTH_ATTACHMENT, glow::DEPTH_COMPONENT24),
        ] {
            let buffer = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, SAMPLES, format, width, height);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, place, glow::RENDERBUFFER, Some(buffer));
        }
        Ok(canvas)
    }
}

fn camera(view: &xr::View) -> Camera {
    let eye = place_of(view.pose);

    // Each eye sees farther to its own side, so the four angles differ.
    let lens = frustum(
        NEAREST_VISIBLE * view.fov.angle_left.tan(),
        NEAREST_VISIBLE * view.fov.angle_right.tan(),
        NEAREST_VISIBLE * view.fov.angle_down.tan(),
        NEAREST_VISIBLE * view.fov.angle_up.tan(),
        NEAREST_VISIBLE,
        FARTHEST_VISIBLE,
    );
    Camera {
        view: lens * eye.inverse(),
        position: eye.w_axis.truncate(),
    }
}
