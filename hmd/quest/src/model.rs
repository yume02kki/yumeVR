//! A 3D model on the GPU, and how it is lit.

use crate::eye_screen::Camera;
use crate::model_file::{Corner, ModelFile, Part, Picture};
use crate::shader::Shader;
use glam::Mat4;
use glow::HasContext;

pub struct ModelPainter {
    shader: Shader,
}

pub struct Model {
    parts: Vec<PartOnGpu>,
    pictures: Vec<glow::Texture>,
}

struct PartOnGpu {
    shape: glow::VertexArray,
    corner_count: i32,
    picture: usize,
}

impl ModelPainter {
    pub fn new(gl: &glow::Context) -> Result<ModelPainter, String> {
        Ok(ModelPainter {
            shader: Shader::new(gl, include_str!("model.vert"), include_str!("model.frag"))?,
        })
    }

    pub fn draw(&self, gl: &glow::Context, camera: &Camera, model: &Model, place: Mat4) {
        self.shader.start(gl);
        self.shader.set_mat4(gl, "camera", camera.view);
        self.shader.set_mat4(gl, "place", place);
        self.shader.set_vec3(gl, "eye", camera.position);
        for part in &model.parts {
            unsafe {
                gl.bind_texture(glow::TEXTURE_2D, Some(model.pictures[part.picture]));
                gl.bind_vertex_array(Some(part.shape));
                gl.draw_elements(glow::TRIANGLES, part.corner_count, glow::UNSIGNED_INT, 0);
                gl.bind_vertex_array(None);
            }
        }
    }
}

impl Model {
    pub fn new(gl: &glow::Context, file: &ModelFile) -> Result<Model, String> {
        let mut parts = Vec::new();
        for part in &file.parts {
            parts.push(PartOnGpu {
                shape: copy_shape(gl, part)?,
                corner_count: part.triangles.len() as i32,
                picture: part.picture,
            });
        }
        let mut pictures = Vec::new();
        for picture in &file.pictures {
            pictures.push(copy_picture(gl, picture)?);
        }
        Ok(Model { parts, pictures })
    }
}

fn copy_shape(gl: &glow::Context, part: &Part) -> Result<glow::VertexArray, String> {
    let corners: Vec<u8> = part.corners.iter().flat_map(corner_bytes).collect();
    let triangles: Vec<u8> = part
        .triangles
        .iter()
        .flat_map(|corner| corner.to_ne_bytes())
        .collect();
    unsafe {
        let shape = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(shape));

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(gl.create_buffer()?));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &corners, glow::STATIC_DRAW);
        let (position, normal, spot) = (3, 3, 2);
        let number = size_of::<f32>() as i32;
        let whole_corner = (position + normal + spot) * number;
        for (slot, count, start) in [
            (0, position, 0),
            (1, normal, position),
            (2, spot, position + normal),
        ] {
            let start = start * number;
            gl.enable_vertex_attrib_array(slot);
            gl.vertex_attrib_pointer_f32(slot, count, glow::FLOAT, false, whole_corner, start);
        }

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(gl.create_buffer()?));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &triangles, glow::STATIC_DRAW);
        gl.bind_vertex_array(None);
        Ok(shape)
    }
}

fn corner_bytes(corner: &Corner) -> Vec<u8> {
    let position = corner.position.to_array();
    let normal = corner.normal.to_array();
    let spot = corner.spot_in_picture.to_array();
    [&position[..], &normal, &spot]
        .concat()
        .iter()
        .flat_map(|number| number.to_ne_bytes())
        .collect()
}

fn copy_picture(gl: &glow::Context, picture: &Picture) -> Result<glow::Texture, String> {
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::SRGB8_ALPHA8 as i32,
            picture.width as i32,
            picture.height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&picture.pixels)),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR_MIPMAP_LINEAR as i32,
        );
        Ok(texture)
    }
}
