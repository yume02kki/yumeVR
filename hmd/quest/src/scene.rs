//! The room you see: a checkered floor with a colored cube on each side of you.

use glam::{Mat4, Vec3, vec3};
use glow::HasContext;

const SKY: Vec3 = vec3(0.02, 0.03, 0.08);
const LIGHT_TILE: Vec3 = vec3(0.30, 0.30, 0.35);
const DARK_TILE: Vec3 = vec3(0.10, 0.10, 0.13);
const FLOOR_RADIUS: i32 = 5;

struct Block {
    center: Vec3,
    size: Vec3,
    color: Vec3,
}

pub struct Scene {
    blocks: Vec<Block>,
    program: glow::Program,
    cube: glow::VertexArray,
}

impl Scene {
    pub fn new(gl: &glow::Context) -> Result<Scene, String> {
        let mut blocks = floor_tiles();
        blocks.extend(cubes_around_you());
        Ok(Scene {
            blocks,
            program: create_program(gl)?,
            cube: create_cube(gl)?,
        })
    }

    pub fn draw(&self, gl: &glow::Context, camera: Mat4) {
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.clear_color(SKY.x, SKY.y, SKY.z, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.cube));
            let camera_slot = gl.get_uniform_location(self.program, "camera");
            gl.uniform_matrix_4_f32_slice(camera_slot.as_ref(), false, &camera.to_cols_array());

            for block in &self.blocks {
                self.set_vec3(gl, "center", block.center);
                self.set_vec3(gl, "size", block.size);
                self.set_vec3(gl, "color", block.color);
                gl.draw_elements(
                    glow::TRIANGLES,
                    CUBE_TRIANGLES.len() as i32,
                    glow::UNSIGNED_BYTE,
                    0,
                );
            }
        }
    }

    fn set_vec3(&self, gl: &glow::Context, name: &str, value: Vec3) {
        unsafe {
            let slot = gl.get_uniform_location(self.program, name);
            gl.uniform_3_f32(slot.as_ref(), value.x, value.y, value.z);
        }
    }
}

fn floor_tiles() -> Vec<Block> {
    let mut tiles = Vec::new();
    for x in -FLOOR_RADIUS..FLOOR_RADIUS {
        for z in -FLOOR_RADIUS..FLOOR_RADIUS {
            let is_light = (x + z) % 2 == 0;
            tiles.push(Block {
                center: vec3(x as f32 + 0.5, -0.05, z as f32 + 0.5),
                size: vec3(1.0, 0.1, 1.0),
                color: if is_light { LIGHT_TILE } else { DARK_TILE },
            });
        }
    }
    tiles
}

/// One on each side, because we don't know which way you face when the app opens.
fn cubes_around_you() -> Vec<Block> {
    let red = cube(vec3(0.0, 1.2, -2.0), vec3(0.8, 0.1, 0.1));
    let green = cube(vec3(2.0, 1.2, 0.0), vec3(0.1, 0.6, 0.2));
    let blue = cube(vec3(0.0, 1.2, 2.0), vec3(0.1, 0.3, 0.9));
    let yellow = cube(vec3(-2.0, 1.2, 0.0), vec3(0.9, 0.6, 0.1));
    vec![red, green, blue, yellow]
}

fn cube(center: Vec3, color: Vec3) -> Block {
    Block {
        center,
        size: Vec3::splat(0.4),
        color,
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

fn create_program(gl: &glow::Context) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [
            (glow::VERTEX_SHADER, include_str!("block.vert")),
            (glow::FRAGMENT_SHADER, include_str!("block.frag")),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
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
        Ok(program)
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
