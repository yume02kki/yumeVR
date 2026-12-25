//! Reads a 3D model from a GLB file, the format the Quest gives its controllers in.

use basisu::{DecodeFlags, TargetFormat, Transcoder};
use glam::{Mat4, Vec2, Vec3};
use gltf::{Document, Gltf, Material, Node, Primitive, Skin, image};
use std::error::Error;

/// The color of a model whose picture we can't read.
const PLASTIC: [f32; 4] = [0.8, 0.8, 0.78, 1.0];

pub struct ModelFile {
    pub parts: Vec<Part>,
    pub pictures: Vec<Picture>,
}

pub struct Part {
    pub corners: Vec<Corner>,
    /// Three numbers per triangle. Each is a place in the list of corners.
    pub triangles: Vec<u32>,
    /// A place in the list of pictures.
    pub picture: usize,
}

pub struct Corner {
    pub position: Vec3,
    pub normal: Vec3,
    pub spot_in_picture: Vec2,
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl ModelFile {
    pub fn read(bytes: &[u8]) -> Result<ModelFile, Box<dyn Error>> {
        // The gltf crate refuses files with KTX2 pictures unless we skip its checks.
        let file = Gltf::from_slice_without_validation(bytes)?;
        let data = file.blob.as_deref().ok_or("the model has no data")?;
        let places = places_of_nodes(&file.document);

        let mut pictures = Vec::new();
        for material in file.document.materials() {
            let picture = read_picture(&file.document, &material, data);
            pictures.push(picture.unwrap_or_else(|error| {
                eprintln!("a controller without its picture: {error}");
                one_color(PLASTIC)
            }));
        }
        let mut parts = Vec::new();
        for node in file.document.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            for primitive in mesh.primitives() {
                parts.push(Part {
                    corners: read_corners(&primitive, &node, &places, data)?,
                    triangles: read_triangles(&primitive, data)?,
                    picture: primitive.material().index().ok_or("no material")?,
                });
            }
        }
        Ok(ModelFile { parts, pictures })
    }
}

/// Each node's place is relative to the node above it. This adds them all up.
fn places_of_nodes(document: &Document) -> Vec<Mat4> {
    let mut places = vec![Mat4::IDENTITY; document.nodes().len()];
    let mut waiting: Vec<(Node, Mat4)> = Vec::new();
    for scene in document.scenes() {
        waiting.extend(scene.nodes().map(|node| (node, Mat4::IDENTITY)));
    }
    while let Some((node, above)) = waiting.pop() {
        let place = above * Mat4::from_cols_array_2d(&node.transform().matrix());
        places[node.index()] = place;
        waiting.extend(node.children().map(|child| (child, place)));
    }
    places
}

fn read_corners(
    primitive: &Primitive,
    node: &Node,
    places: &[Mat4],
    data: &[u8],
) -> Result<Vec<Corner>, &'static str> {
    let reader = primitive.reader(|_| Some(data));
    let positions = reader.read_positions().ok_or("the model has no corners")?;
    let normals = reader.read_normals().ok_or("the model has no normals")?;
    let spots = reader
        .read_tex_coords(0)
        .ok_or("the model has no spots in its picture")?;

    let mut corners: Vec<Corner> = positions
        .zip(normals)
        .zip(spots.into_f32())
        .map(|((position, normal), spot)| Corner {
            position: position.into(),
            normal: normal.into(),
            spot_in_picture: spot.into(),
        })
        .collect();

    let bones = node.skin().map(|skin| places_of_bones(&skin, places, data));
    let joints = reader.read_joints(0).map(|joints| joints.into_u16());
    let weights = reader.read_weights(0).map(|weights| weights.into_f32());
    if let (Some(bones), Some(joints), Some(weights)) = (bones, joints, weights) {
        for (corner, (joints, weights)) in corners.iter_mut().zip(joints.zip(weights)) {
            let mut place = Mat4::ZERO;
            for (joint, weight) in joints.into_iter().zip(weights) {
                place += bones[joint as usize] * weight;
            }
            corner.move_to(place);
        }
    } else {
        for corner in &mut corners {
            corner.move_to(places[node.index()]);
        }
    }
    Ok(corners)
}

impl Corner {
    fn move_to(&mut self, place: Mat4) {
        self.position = place.transform_point3(self.position);
        self.normal = place.transform_vector3(self.normal).normalize_or_zero();
    }
}

/// The model is stored in one pose. Each bone moves its corners from there to where they belong.
fn places_of_bones(skin: &Skin, places: &[Mat4], data: &[u8]) -> Vec<Mat4> {
    let mut bones: Vec<Mat4> = skin.joints().map(|joint| places[joint.index()]).collect();
    let reader = skin.reader(|_| Some(data));
    if let Some(stored_poses) = reader.read_inverse_bind_matrices() {
        for (bone, stored_pose) in bones.iter_mut().zip(stored_poses) {
            *bone *= Mat4::from_cols_array_2d(&stored_pose);
        }
    }
    bones
}

fn read_triangles(primitive: &Primitive, data: &[u8]) -> Result<Vec<u32>, &'static str> {
    let reader = primitive.reader(|_| Some(data));
    let triangles = reader.read_indices().ok_or("the model has no triangles")?;
    Ok(triangles.into_u32().collect())
}

fn read_picture(
    document: &Document,
    material: &Material,
    data: &[u8],
) -> Result<Picture, Box<dyn Error>> {
    let look = material.pbr_metallic_roughness();
    let Some(texture) = look.base_color_texture() else {
        return Ok(one_color(look.base_color_factor()));
    };
    let source = texture
        .texture()
        .extension_value("KHR_texture_basisu")
        .and_then(|picture| picture["source"].as_u64())
        .ok_or("the model's picture is not KTX2")?;
    let image = document.images().nth(source as usize);
    let Some(image::Source::View { view, .. }) = image.map(|image| image.source()) else {
        return Err("the model's picture is not in the file".into());
    };

    let bytes = &data[view.offset()..view.offset() + view.length()];
    let ktx2 = Transcoder::new(bytes).map_err(|error| format!("{error:?}"))?;
    let (width, height) = ktx2.base_dimensions();
    Ok(Picture {
        width,
        height,
        pixels: ktx2
            .transcode(0, TargetFormat::Rgba32, DecodeFlags::NONE)
            .map_err(|error| format!("{error:?}"))?,
    })
}

fn one_color(color: [f32; 4]) -> Picture {
    Picture {
        width: 1,
        height: 1,
        pixels: color.map(|part| (part * 255.0) as u8).to_vec(),
    }
}
