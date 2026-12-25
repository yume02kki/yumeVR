//! The window that floats in the room: where it is, what you point at, and how it moves.

use crate::controllers::Pointer;
use crate::drawing::{Button, Drawing, load_fonts};
use crate::fade::Fade;
use crate::hmd::pose_of;
use crate::window_painter::{Look, MARGIN, WindowPainter};
use glam::{Mat4, Vec2, Vec3, Vec4, vec2, vec3};
use openxr as xr;
use resvg::usvg::FontdbResolver;
use std::error::Error;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

/// The width and height of screens/window.svg.
pub const DRAWING_SIZE: Vec2 = vec2(1200.0, 800.0);
const METERS_PER_UNIT: f32 = 0.0011;
const DISTANCE_FROM_YOU: f32 = 1.5;
const BELOW_YOUR_EYES: f32 = 0.1;

const SECONDS_TO_OPEN: f32 = 0.2;
const SECONDS_TO_CHANGE: f32 = 0.3;
const SECONDS_TO_LIGHT_UP: f32 = 0.12;
const SECONDS_TO_PUSH_IN: f32 = 0.06;
const SECONDS_PER_SPIN: f32 = 1.2;
const SIZE_WHEN_CLOSED: f32 = 0.94;
const DOT_RADIUS: f32 = 7.0;

pub struct Window {
    place: Mat4,
    svg: String,
    drawing: Drawing,
    next_drawing: Option<JoinHandle<Result<Drawing, String>>>,
    fonts: Arc<FontdbResolver>,
    painter: WindowPainter,
    opening: Fade,
    changing: Fade,
    lighting_up: Fade,
    pushing_in: Fade,
    lit_button: Vec4,
    spin: f32,
}

/// Where a ray meets the window, both in the room and in the drawing.
pub struct Hit {
    pub point: Vec3,
    pub spot: Vec2,
    pub trigger_is_held: bool,
}

impl Window {
    pub fn new(
        gl: &glow::Context,
        session: &xr::Session<xr::OpenGlEs>,
        svg: String,
    ) -> Result<Window, Box<dyn Error>> {
        let fonts = Arc::new(load_fonts());
        let drawing = Drawing::new(&svg, &fonts)?;
        let mut painter = WindowPainter::new(gl, session)?;
        painter.change_picture(gl, &drawing.pixels);
        Ok(Window {
            place: Mat4::IDENTITY,
            svg,
            drawing,
            next_drawing: None,
            fonts,
            painter,
            opening: Fade::new(SECONDS_TO_OPEN),
            changing: Fade::new(SECONDS_TO_CHANGE),
            lighting_up: Fade::new(SECONDS_TO_LIGHT_UP),
            pushing_in: Fade::new(SECONDS_TO_PUSH_IN),
            lit_button: Vec4::ZERO,
            spin: 0.0,
        })
    }

    /// Opens in front of you, then stays there, so you can look around it.
    pub fn open_or_close(&mut self, is_open: bool, head: Mat4, seconds: f32) {
        if is_open && self.opening.is_at_start() {
            self.move_in_front_of(head);
        }
        self.opening.update(is_open, seconds);
    }

    /// Drawing takes longer than one frame, so another thread does it.
    pub fn show(&mut self, gl: &glow::Context, svg: String) -> Result<(), Box<dyn Error>> {
        if let Some(thread) = self.next_drawing.take_if(|thread| thread.is_finished()) {
            self.drawing = thread.join().map_err(|_| "drawing the menu failed")??;
            self.painter.change_picture(gl, &self.drawing.pixels);
            self.changing.restart();
        }
        if svg != self.svg && self.next_drawing.is_none() {
            self.svg = svg.clone();
            let fonts = self.fonts.clone();
            self.next_drawing = Some(thread::spawn(move || Drawing::new(&svg, &fonts)));
        }
        Ok(())
    }

    pub fn paint(&mut self, gl: &glow::Context, hits: &[Hit], seconds: f32) -> xr::Result<()> {
        if self.opening.is_at_start() {
            return Ok(());
        }
        self.changing.update(true, seconds);
        self.light_up_button(hits, seconds);
        self.spin = (self.spin + seconds / SECONDS_PER_SPIN).fract();

        let mut dots = [Vec3::ZERO; 2];
        for (dot, hit) in dots.iter_mut().zip(hits) {
            *dot = hit.spot.extend(DOT_RADIUS);
        }
        self.painter.paint(
            gl,
            &Look {
                opened: self.opening.amount(),
                changed: self.changing.amount(),
                button: self.lit_button,
                lit: self.lighting_up.amount(),
                pushed: self.pushing_in.amount(),
                dots,
                spinner: self.drawing.spinner,
                spin: self.spin,
            },
        )
    }

    pub fn hit_from(&self, pointer: &Pointer) -> Option<Hit> {
        let seen_from_window = self.place.inverse() * pointer.aim;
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
            trigger_is_held: pointer.trigger_is_held,
        })
    }

    /// Buttons rest until a new screen is fully there.
    pub fn button_at(&self, spot: Vec2) -> Option<&Button> {
        let is_ready = self.next_drawing.is_none() && self.changing.is_at_end();
        self.drawing.button_at(spot).filter(|_| is_ready)
    }

    /// Hands the picture to OpenXR, which puts it in the room itself. That keeps text sharpest.
    pub fn layer<'a>(
        &'a self,
        floor: &'a xr::Space,
    ) -> Option<xr::CompositionLayerQuad<'a, xr::OpenGlEs>> {
        if self.opening.is_at_start() {
            return None;
        }
        let growth = SIZE_WHEN_CLOSED + (1.0 - SIZE_WHEN_CLOSED) * self.opening.amount();
        let size = (DRAWING_SIZE + 2.0 * MARGIN) * METERS_PER_UNIT * growth;
        Some(
            xr::CompositionLayerQuad::new()
                .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
                .space(floor)
                .sub_image(self.painter.picture())
                .pose(pose_of(self.place))
                .size(xr::Extent2Df {
                    width: size.x,
                    height: size.y,
                }),
        )
    }

    fn light_up_button(&mut self, hits: &[Hit], seconds: f32) {
        let mut is_lit = false;
        let mut is_pushed = false;
        for hit in hits {
            let Some(area) = self.button_at(hit.spot).map(|button| button.area) else {
                continue;
            };
            if area != self.lit_button {
                self.lit_button = area;
                self.lighting_up.restart();
            }
            is_lit = true;
            is_pushed |= hit.trigger_is_held;
        }
        self.lighting_up.update(is_lit, seconds);
        self.pushing_in.update(is_pushed, seconds);
    }

    /// Stays upright, even if you look up or down when it opens.
    fn move_in_front_of(&mut self, head: Mat4) {
        let position = head.w_axis.truncate();
        let forward = head.transform_vector3(Vec3::NEG_Z);
        let turn = Mat4::from_rotation_y((-forward.x).atan2(-forward.z));
        let from_head = vec3(0.0, -BELOW_YOUR_EYES, -DISTANCE_FROM_YOU);
        self.place = Mat4::from_translation(position) * turn * Mat4::from_translation(from_head);
    }
}
