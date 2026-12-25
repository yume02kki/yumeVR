//! Paints the window's picture, with everything on it that moves.

use crate::drawing::PIXELS_PER_UNIT;
use crate::shader::Shader;
use crate::window::DRAWING_SIZE;
use glam::{Vec2, Vec3, Vec4};
use glow::HasContext;
use openxr as xr;
use resvg::tiny_skia::Pixmap;
use std::error::Error;
use std::num::NonZeroU32;

/// Empty space around the window for its shadow, in the drawing's units.
pub const MARGIN: Vec2 = Vec2::splat(48.0);
/// Smaller copies of the picture keep the text calm when the window is far away.
const SMALLER_COPIES: u32 = 4;

/// What the window looks like in this frame. Every number without a unit goes from 0 to 1.
pub struct Look {
    pub opened: f32,
    /// From the old picture to the new one.
    pub changed: f32,
    /// The button you point at: left, top, right, bottom.
    pub button: Vec4,
    pub lit: f32,
    pub pushed: f32,
    /// Center and radius of the dot at the end of each ray. No radius, no dot.
    pub dots: [Vec3; 2],
    pub pointed_at: f32,
    /// You are moving the window.
    pub held: f32,
    pub spinner: Vec3,
    pub spin: f32,
}

pub struct WindowPainter {
    swapchain: xr::Swapchain<xr::OpenGlEs>,
    images: Vec<u32>,
    width: i32,
    height: i32,
    framebuffer: glow::Framebuffer,
    shader: Shader,
    old_picture: glow::Texture,
    new_picture: glow::Texture,
}

impl WindowPainter {
    pub fn new(
        gl: &glow::Context,
        session: &xr::Session<xr::OpenGlEs>,
    ) -> Result<WindowPainter, Box<dyn Error>> {
        let size = ((DRAWING_SIZE + 2.0 * MARGIN) * PIXELS_PER_UNIT).as_uvec2();
        let swapchain = session.create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                | xr::SwapchainUsageFlags::SAMPLED,
            format: glow::SRGB8_ALPHA8,
            sample_count: 1,
            width: size.x,
            height: size.y,
            face_count: 1,
            array_size: 1,
            mip_count: 1 + SMALLER_COPIES,
        })?;
        Ok(WindowPainter {
            images: swapchain.enumerate_images()?,
            swapchain,
            width: size.x as i32,
            height: size.y as i32,
            framebuffer: unsafe { gl.create_framebuffer()? },
            shader: Shader::new(gl, include_str!("window.vert"), include_str!("window.frag"))?,
            old_picture: unsafe { gl.create_texture()? },
            new_picture: unsafe { gl.create_texture()? },
        })
    }

    pub fn change_picture(&mut self, gl: &glow::Context, pixels: &Pixmap) {
        std::mem::swap(&mut self.old_picture, &mut self.new_picture);
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.new_picture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::SRGB8_ALPHA8 as i32,
                pixels.width() as i32,
                pixels.height() as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(pixels.data())),
            );
            for (setting, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, setting, value as i32);
            }
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, look: &Look) -> xr::Result<()> {
        let index = self.swapchain.acquire_image()?;
        self.swapchain.wait_image(xr::Duration::INFINITE)?;
        let image = NonZeroU32::new(self.images[index as usize]).map(glow::NativeTexture);

        self.set_look(gl, look);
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
            gl.disable(glow::DEPTH_TEST);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.old_picture));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.new_picture));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

            gl.bind_texture(glow::TEXTURE_2D, image);
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
        self.swapchain.release_image()
    }

    pub fn picture(&self) -> xr::SwapchainSubImage<'_, xr::OpenGlEs> {
        xr::SwapchainSubImage::new()
            .swapchain(&self.swapchain)
            .image_rect(xr::Rect2Di {
                offset: xr::Offset2Di { x: 0, y: 0 },
                extent: xr::Extent2Di {
                    width: self.width,
                    height: self.height,
                },
            })
    }

    fn set_look(&self, gl: &glow::Context, look: &Look) {
        let shader = &self.shader;
        shader.start(gl);
        shader.set_int(gl, "new_picture", 0);
        shader.set_int(gl, "old_picture", 1);
        shader.set_vec2(gl, "size", DRAWING_SIZE);
        shader.set_vec2(gl, "margin", MARGIN);
        shader.set_float(gl, "opened", look.opened);
        shader.set_float(gl, "changed", look.changed);
        shader.set_vec4(gl, "button", look.button);
        shader.set_float(gl, "lit", look.lit);
        shader.set_float(gl, "pushed", look.pushed);
        shader.set_vec3(gl, "dots[0]", look.dots[0]);
        shader.set_vec3(gl, "dots[1]", look.dots[1]);
        shader.set_float(gl, "pointed_at", look.pointed_at);
        shader.set_float(gl, "held", look.held);
        shader.set_vec3(gl, "spinner", look.spinner);
        shader.set_float(gl, "spin", look.spin);
    }
}
