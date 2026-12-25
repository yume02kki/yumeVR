//! The window that floats in the room and shows the menu.

use crate::drawing::{Drawing, load_fonts};
use crate::shader::Shader;
use glam::{Mat4, Vec2, Vec3, vec2, vec3};
use glow::HasContext;
use resvg::usvg::FontdbResolver;
use std::error::Error;

/// The width and height of screens/window.svg.
const DRAWING_SIZE: Vec2 = vec2(1200.0, 800.0);
const METERS_PER_UNIT: f32 = 0.001;
const DISTANCE_FROM_YOU: f32 = 1.5;
const BELOW_YOUR_EYES: f32 = 0.1;

pub struct Window {
    place: Mat4,
    svg: String,
    drawing: Drawing,
    fonts: FontdbResolver,
    texture: glow::Texture,
    shader: Shader,
}

/// Where a ray meets the window, both in the room and in the drawing.
pub struct Hit {
    pub point: Vec3,
    pub spot: Vec2,
}

impl Window {
    pub fn new(gl: &glow::Context, svg: String) -> Result<Window, Box<dyn Error>> {
        let fonts = load_fonts();
        let window = Window {
            place: Mat4::IDENTITY,
            drawing: Drawing::new(&svg, &fonts)?,
            svg,
            fonts,
            texture: unsafe { gl.create_texture()? },
            shader: Shader::new(gl, include_str!("window.vert"), include_str!("window.frag"))?,
        };
        window.copy_to_gpu(gl)?;
        Ok(window)
    }

    pub fn show(&mut self, gl: &glow::Context, svg: String) -> Result<(), Box<dyn Error>> {
        if svg != self.svg {
            self.drawing = Drawing::new(&svg, &self.fonts)?;
            self.svg = svg;
            self.copy_to_gpu(gl)?;
        }
        Ok(())
    }

    /// Stays upright, even if you look up or down when it opens.
    pub fn move_in_front_of(&mut self, head: Mat4) {
        let position = head.w_axis.truncate();
        let forward = head.transform_vector3(Vec3::NEG_Z);
        let turn = Mat4::from_rotation_y((-forward.x).atan2(-forward.z));
        let from_head = vec3(0.0, -BELOW_YOUR_EYES, -DISTANCE_FROM_YOU);
        self.place = Mat4::from_translation(position) * turn * Mat4::from_translation(from_head);
    }

    /// The ray goes straight ahead from the given place, like a controller points.
    pub fn hit_from(&self, place: Mat4) -> Option<Hit> {
        let seen_from_window = self.place.inverse() * place;
        let start = seen_from_window.w_axis.truncate();
        let direction = seen_from_window.transform_vector3(Vec3::NEG_Z);
        let is_in_front = start.z > 0.0 && direction.z < 0.0;
        if !is_in_front {
            return None;
        }

        let on_window = start - direction * (start.z / direction.z);
        let from_center = vec2(on_window.x, -on_window.y) / METERS_PER_UNIT;
        let spot = DRAWING_SIZE / 2.0 + from_center;
        let is_inside = spot.cmpge(Vec2::ZERO).all() && spot.cmplt(DRAWING_SIZE).all();
        is_inside.then(|| Hit {
            point: self.place.transform_point3(on_window),
            spot,
        })
    }

    pub fn button_at(&self, spot: Vec2) -> Option<&str> {
        self.drawing.button_at(spot)
    }

    pub fn draw(&self, gl: &glow::Context, camera: Mat4) {
        self.shader.start(gl);
        self.shader.set_mat4(gl, "camera", camera);
        self.shader.set_mat4(gl, "place", self.place);
        self.shader
            .set_vec2(gl, "size", DRAWING_SIZE * METERS_PER_UNIT);
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            // The room shows through the window's round corners.
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.disable(glow::BLEND);
        }
    }

    fn copy_to_gpu(&self, gl: &glow::Context) -> Result<(), &'static str> {
        let pixels = self.drawing.pixels().ok_or("the menu has no size")?;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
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
            // Smaller copies keep the text calm when the window is far away.
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as i32,
            );
            for direction in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, direction, glow::CLAMP_TO_EDGE as i32);
            }
        }
        Ok(())
    }
}
