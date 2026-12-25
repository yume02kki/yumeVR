//! One eye: the images it draws into, and the camera that matches how that eye sees.

use crate::scene::Scene;
use glam::camera::rh::proj::opengl::frustum;
use glam::{Mat4, Quat, Vec3};
use glow::HasContext;
use openxr as xr;
use std::error::Error;
use std::num::NonZeroU32;

const NEAREST_VISIBLE: f32 = 0.05;
const FARTHEST_VISIBLE: f32 = 100.0;

pub struct EyeScreen {
    swapchain: xr::Swapchain<xr::OpenGlEs>,
    images: Vec<u32>,
    framebuffer: glow::Framebuffer,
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
        let framebuffer = create_framebuffer(gl, width, height)?;

        Ok(EyeScreen {
            swapchain,
            images,
            framebuffer,
            width,
            height,
        })
    }

    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene, view: &xr::View) -> xr::Result<()> {
        let index = self.swapchain.acquire_image()?;
        self.swapchain.wait_image(xr::Duration::INFINITE)?;

        let image = NonZeroU32::new(self.images[index as usize]).map(glow::NativeTexture);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                image,
                0,
            );
            gl.viewport(0, 0, self.width, self.height);
        }
        scene.draw(gl, camera(view));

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

/// The color image changes every frame, so only depth is attached here.
fn create_framebuffer(
    gl: &glow::Context,
    width: i32,
    height: i32,
) -> Result<glow::Framebuffer, String> {
    unsafe {
        let depth = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, width, height);

        let framebuffer = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_renderbuffer(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::RENDERBUFFER,
            Some(depth),
        );
        Ok(framebuffer)
    }
}

/// Turns a point in the room into a point on this eye's screen.
fn camera(view: &xr::View) -> Mat4 {
    let position = view.pose.position;
    let rotation = view.pose.orientation;
    let eye_in_room = Mat4::from_rotation_translation(
        Quat::from_xyzw(rotation.x, rotation.y, rotation.z, rotation.w),
        Vec3::new(position.x, position.y, position.z),
    );
    let room_seen_from_eye = eye_in_room.inverse();

    // Each eye sees farther to its own side, so the four angles differ.
    let lens = frustum(
        NEAREST_VISIBLE * view.fov.angle_left.tan(),
        NEAREST_VISIBLE * view.fov.angle_right.tan(),
        NEAREST_VISIBLE * view.fov.angle_down.tan(),
        NEAREST_VISIBLE * view.fov.angle_up.tan(),
        NEAREST_VISIBLE,
        FARTHEST_VISIBLE,
    );
    lens * room_seen_from_eye
}
