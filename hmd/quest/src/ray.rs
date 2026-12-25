//! The thin line of light from a controller to the window.

use crate::eye_screen::Camera;
use crate::shader::Shader;
use glam::Vec3;
use glow::HasContext;

pub struct Ray {
    pub start: Vec3,
    pub end: Vec3,
}

pub struct RayPainter {
    shader: Shader,
}

impl RayPainter {
    pub fn new(gl: &glow::Context) -> Result<RayPainter, String> {
        Ok(RayPainter {
            shader: Shader::new(gl, include_str!("ray.vert"), include_str!("ray.frag"))?,
        })
    }

    pub fn draw(&self, gl: &glow::Context, camera: &Camera, rays: &[Ray]) {
        self.shader.start(gl);
        self.shader.set_mat4(gl, "camera", camera.view);
        self.shader.set_vec3(gl, "eye", camera.position);
        unsafe {
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            for ray in rays {
                self.shader.set_vec3(gl, "start", ray.start);
                self.shader.set_vec3(gl, "end", ray.end);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.disable(glow::BLEND);
        }
    }
}
