//! One eye's images for the game's picture. The picture arrives finished, so it needs no depth.

use glow::HasContext;
use openxr as xr;
use std::error::Error;
use std::num::NonZeroU32;

pub struct GameScreen {
    swapchain: xr::Swapchain<xr::OpenGlEs>,
    images: Vec<u32>,
    framebuffer: glow::Framebuffer,
    width: i32,
    height: i32,
}

impl GameScreen {
    pub fn new(
        session: &xr::Session<xr::OpenGlEs>,
        gl: &glow::Context,
        width: u32,
        height: u32,
    ) -> Result<GameScreen, Box<dyn Error>> {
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
        Ok(GameScreen {
            images: swapchain.enumerate_images()?,
            swapchain,
            framebuffer: unsafe { gl.create_framebuffer()? },
            width: width as i32,
            height: height as i32,
        })
    }

    /// Whatever is drawn after this lands in the eye's next image.
    pub fn start_drawing(&mut self, gl: &glow::Context) -> xr::Result<()> {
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
        Ok(())
    }

    pub fn finish_drawing(&mut self) -> xr::Result<()> {
        self.swapchain.release_image()
    }

    /// Tells OpenXR where the eye was when the PC drew this picture, and how wide it saw.
    pub fn picture(
        &self,
        eye: xr::Posef,
        field_of_view: xr::Fovf,
    ) -> xr::CompositionLayerProjectionView<'_, xr::OpenGlEs> {
        let whole_image = xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: xr::Extent2Di {
                width: self.width,
                height: self.height,
            },
        };
        xr::CompositionLayerProjectionView::new()
            .pose(eye)
            .fov(field_of_view)
            .sub_image(
                xr::SwapchainSubImage::new()
                    .swapchain(&self.swapchain)
                    .image_rect(whole_image),
            )
    }
}
