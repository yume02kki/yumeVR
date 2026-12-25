//! A small program that runs on the GPU and decides where things show and in which color.

use glam::{Mat4, Vec2, Vec3, Vec4};
use glow::HasContext;

pub struct Shader {
    program: glow::Program,
}

impl Shader {
    pub fn new(
        gl: &glow::Context,
        vertex_code: &str,
        fragment_code: &str,
    ) -> Result<Shader, String> {
        unsafe {
            let program = gl.create_program()?;
            for (kind, code) in [
                (glow::VERTEX_SHADER, vertex_code),
                (glow::FRAGMENT_SHADER, fragment_code),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, code);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            Ok(Shader { program })
        }
    }

    pub fn start(&self, gl: &glow::Context) {
        unsafe { gl.use_program(Some(self.program)) }
    }

    pub fn set_mat4(&self, gl: &glow::Context, name: &str, value: Mat4) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_matrix_4_f32_slice(slot.as_ref(), false, &value.to_cols_array());
        }
    }

    pub fn set_vec3(&self, gl: &glow::Context, name: &str, value: Vec3) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_3_f32(slot.as_ref(), value.x, value.y, value.z);
        }
    }

    pub fn set_vec2(&self, gl: &glow::Context, name: &str, value: Vec2) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_2_f32(slot.as_ref(), value.x, value.y);
        }
    }

    pub fn set_vec4(&self, gl: &glow::Context, name: &str, value: Vec4) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_4_f32(slot.as_ref(), value.x, value.y, value.z, value.w);
        }
    }

    pub fn set_float(&self, gl: &glow::Context, name: &str, value: f32) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_1_f32(slot.as_ref(), value);
        }
    }

    pub fn set_int(&self, gl: &glow::Context, name: &str, value: i32) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_1_i32(slot.as_ref(), value);
        }
    }
}
