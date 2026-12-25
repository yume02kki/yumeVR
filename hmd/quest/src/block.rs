//! Draws colored blocks. The floor, the controllers and their rays are all made of them.

use crate::shader::Shader;
use glam::{Mat4, Vec3};
use glow::HasContext;

pub struct Block {
    /// Moves, turns and stretches a cube of one meter.
    pub place: Mat4,
    pub color: Vec3,
}

pub struct BlockPainter {
    shader: Shader,
    cube: glow::VertexArray,
}

impl BlockPainter {
    pub fn new(gl: &glow::Context) -> Result<BlockPainter, String> {
        Ok(BlockPainter {
            shader: Shader::new(gl, include_str!("block.vert"), include_str!("block.frag"))?,
            cube: create_cube(gl)?,
        })
    }

    pub fn draw(&self, gl: &glow::Context, camera: Mat4, blocks: &[Block]) {
        self.shader.start(gl);
        self.shader.set_mat4(gl, "camera", camera);
        unsafe { gl.bind_vertex_array(Some(self.cube)) };
        for block in blocks {
            self.shader.set_mat4(gl, "place", block.place);
            self.shader.set_vec3(gl, "color", block.color);
            let count = CUBE_TRIANGLES.len() as i32;
            unsafe { gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_BYTE, 0) };
        }
        unsafe { gl.bind_vertex_array(None) };
    }
}

/// Copies the cube's corners and triangles to the GPU.
fn create_cube(gl: &glow::Context) -> Result<glow::VertexArray, String> {
    let corner_bytes: Vec<u8> = CUBE_CORNERS
        .iter()
        .flat_map(|number| number.to_ne_bytes())
        .collect();
    unsafe {
        let cube = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(cube));

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(gl.create_buffer()?));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &corner_bytes, glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 0, 0);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(gl.create_buffer()?));
        gl.buffer_data_u8_slice(
            glow::ELEMENT_ARRAY_BUFFER,
            &CUBE_TRIANGLES,
            glow::STATIC_DRAW,
        );
        Ok(cube)
    }
}

#[rustfmt::skip]
const CUBE_CORNERS: [f32; 24] = [
    -0.5, -0.5, -0.5,
     0.5, -0.5, -0.5,
     0.5,  0.5, -0.5,
    -0.5,  0.5, -0.5,
    -0.5, -0.5,  0.5,
     0.5, -0.5,  0.5,
     0.5,  0.5,  0.5,
    -0.5,  0.5,  0.5,
];

/// Two triangles for each of the six sides. The numbers are rows in CUBE_CORNERS.
#[rustfmt::skip]
const CUBE_TRIANGLES: [u8; 36] = [
    0, 1, 2,  0, 2, 3,
    4, 5, 6,  4, 6, 7,
    0, 1, 5,  0, 5, 4,
    3, 2, 6,  3, 6, 7,
    0, 3, 7,  0, 7, 4,
    1, 2, 6,  1, 6, 5,
];
