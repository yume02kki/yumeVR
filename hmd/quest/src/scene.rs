//! What floats in your room: the menu's window, your controllers, and a ray from each.

use crate::controller_view::ControllerView;
use crate::eye_screen::Camera;
use crate::hmd::{Frame, Hmd, place_of};
use crate::menu::Menu;
use crate::model::ModelPainter;
use crate::ray::{Ray, RayPainter};
use crate::window::Window;
use glam::Mat4;
use glow::HasContext;
use std::error::Error;

pub struct Scene {
    menu: Menu,
    pub window: Window,
    controllers: [ControllerView; 2],
    /// Where each controller is. None while it is off or out of sight.
    grips: [Option<Mat4>; 2],
    model_painter: ModelPainter,
    rays: Vec<Ray>,
    ray_painter: RayPainter,
}

impl Scene {
    pub fn new(gl: &glow::Context, hmd: &Hmd) -> Result<Scene, Box<dyn Error>> {
        let menu = Menu::new();
        Ok(Scene {
            window: Window::new(gl, &hmd.session, menu.svg())?,
            menu,
            controllers: [ControllerView::new(), ControllerView::new()],
            grips: [None; 2],
            model_painter: ModelPainter::new(gl)?,
            rays: Vec::new(),
            ray_painter: RayPainter::new(gl)?,
        })
    }

    pub fn update(
        &mut self,
        gl: &glow::Context,
        hmd: &Hmd,
        frame: &Frame,
    ) -> Result<(), Box<dyn Error>> {
        if self.menu.update_menu_button(frame.menu_button_is_held) {
            self.window.open_again();
        }
        self.menu.play_the_pc();
        let head = place_of(frame.eyes[0].pose);
        self.window
            .open_or_close(self.menu.is_open(), head, frame.seconds);
        self.window.drag(&frame.pointers, head, frame.seconds);

        self.grips = [None; 2];
        self.rays.clear();
        let mut hits = Vec::new();
        for pointer in &frame.pointers {
            self.controllers[pointer.hand].update(gl, hmd, pointer.hand);
            self.grips[pointer.hand] = Some(pointer.grip);
            if !self.menu.is_open() {
                continue;
            }
            let Some(hit) = self.window.hit_from(pointer) else {
                continue;
            };
            self.rays.push(Ray {
                start: pointer.aim.w_axis.truncate(),
                end: hit.point,
            });
            if pointer.trigger_just_pulled
                && let Some(button) = self.window.button_at(hit.spot)
            {
                self.menu.press(&button.name);
            }
            hits.push(hit);
        }

        self.window.show(gl, self.menu.svg())?;
        self.window.paint(gl, &hits, frame.seconds)?;
        Ok(())
    }

    /// The window is not drawn here. OpenXR shows its picture behind this one.
    pub fn draw(&self, gl: &glow::Context, camera: &Camera) {
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }
        for (controller, grip) in self.controllers.iter().zip(self.grips) {
            if let (ControllerView::Ready(model), Some(grip)) = (controller, grip) {
                self.model_painter.draw(gl, camera, model, grip);
            }
        }
        self.ray_painter.draw(gl, camera, &self.rays);
    }
}
