//! What you see: a dark floor, the menu's window, and a ray from each controller.

use crate::block::{Block, BlockPainter};
use crate::controllers::Pointer;
use crate::hmd::{Frame, place_of};
use crate::menu::Menu;
use crate::window::{Hit, Window};
use glam::{Mat4, Vec3, vec3};
use glow::HasContext;
use std::error::Error;

const SKY: Vec3 = vec3(0.003, 0.004, 0.006);
const LIGHT_TILE: Vec3 = vec3(0.025, 0.028, 0.050);
const DARK_TILE: Vec3 = vec3(0.008, 0.009, 0.017);
const CONTROLLER: Vec3 = vec3(0.65, 0.65, 0.62);
const RAY: Vec3 = vec3(0.90, 0.88, 0.82);

const FLOOR_RADIUS: i32 = 5;
const RAY_LENGTH: f32 = 1.0;
const RAY_THICKNESS: f32 = 0.003;
const DOT_SIZE: f32 = 0.012;

pub struct Scene {
    painter: BlockPainter,
    floor: Vec<Block>,
    pointers: Vec<Block>,
    menu: Menu,
    window: Window,
    window_has_a_place: bool,
}

impl Scene {
    pub fn new(gl: &glow::Context) -> Result<Scene, Box<dyn Error>> {
        let menu = Menu::new();
        Ok(Scene {
            painter: BlockPainter::new(gl)?,
            floor: floor_tiles(),
            pointers: Vec::new(),
            window: Window::new(gl, menu.svg())?,
            menu,
            window_has_a_place: false,
        })
    }

    pub fn update(&mut self, gl: &glow::Context, frame: &Frame) -> Result<(), Box<dyn Error>> {
        self.menu.update_menu_button(frame.menu_button_is_held);
        self.menu.play_the_pc();
        self.place_window(frame);

        self.pointers.clear();
        for pointer in &frame.pointers {
            let hit = if self.menu.is_open() {
                self.window.hit_from(pointer.place)
            } else {
                None
            };
            self.pointers.extend(blocks_of(pointer, &hit));

            if let Some(hit) = hit
                && pointer.trigger_just_pulled
                && let Some(button) = self.window.button_at(hit.spot)
            {
                self.menu.press(button);
            }
        }

        self.window.show(gl, self.menu.svg())
    }

    pub fn draw(&self, gl: &glow::Context, camera: Mat4) {
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.clear_color(SKY.x, SKY.y, SKY.z, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }
        self.painter.draw(gl, camera, &self.floor);
        self.painter.draw(gl, camera, &self.pointers);
        if self.menu.is_open() {
            self.window.draw(gl, camera);
        }
    }

    /// The window stays where it opened, so you can look around it.
    fn place_window(&mut self, frame: &Frame) {
        if !self.menu.is_open() {
            self.window_has_a_place = false;
        } else if !self.window_has_a_place
            && let Some(eye) = frame.eyes.first()
        {
            self.window.move_in_front_of(place_of(eye.pose));
            self.window_has_a_place = true;
        }
    }
}

fn floor_tiles() -> Vec<Block> {
    let mut tiles = Vec::new();
    for x in -FLOOR_RADIUS..FLOOR_RADIUS {
        for z in -FLOOR_RADIUS..FLOOR_RADIUS {
            let is_light = (x + z) % 2 == 0;
            let center = vec3(x as f32 + 0.5, -0.05, z as f32 + 0.5);
            tiles.push(Block {
                place: Mat4::from_translation(center) * Mat4::from_scale(vec3(1.0, 0.1, 1.0)),
                color: if is_light { LIGHT_TILE } else { DARK_TILE },
            });
        }
    }
    tiles
}

/// The controller, its ray, and a dot where the ray meets the window.
fn blocks_of(pointer: &Pointer, hit: &Option<Hit>) -> Vec<Block> {
    let position = pointer.place.w_axis.truncate();
    let ray_length = match hit {
        Some(hit) => hit.point.distance(position),
        None => RAY_LENGTH,
    };
    let ray_center = Mat4::from_translation(vec3(0.0, 0.0, -ray_length / 2.0));
    let ray_size = Mat4::from_scale(vec3(RAY_THICKNESS, RAY_THICKNESS, ray_length));

    let mut blocks = vec![
        Block {
            place: pointer.place * Mat4::from_scale(vec3(0.04, 0.03, 0.12)),
            color: CONTROLLER,
        },
        Block {
            place: pointer.place * ray_center * ray_size,
            color: RAY,
        },
    ];
    if let Some(hit) = hit {
        blocks.push(Block {
            place: Mat4::from_translation(hit.point) * Mat4::from_scale(Vec3::splat(DOT_SIZE)),
            color: RAY,
        });
    }
    blocks
}
