//! What floats in your room: the menu's window, your controllers, and a ray from each.

use crate::controller_view::ControllerView;
use crate::decoder::Decoder;
use crate::eye_screen::Camera;
use crate::game_picture::GamePicture;
use crate::hmd::{Frame, Hmd, place_of};
use crate::menu::{Menu, Wish};
use crate::model::ModelPainter;
use crate::movement::movement_for_the_pc;
use crate::pc::{Pc, PcStatus};
use crate::ray::{Ray, RayPainter};
use crate::window::Window;
use glam::{Mat4, vec3};
use glow::HasContext;
use std::error::Error;
use yume_common::{eye_distance_from, eye_distance_in_tenths_of_a_millimetre};

pub struct Scene {
    pc: Pc,
    /// None on an HMD whose video chip would not start. The menu still works then.
    decoder: Option<Decoder>,
    pub game: GamePicture,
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
    pub fn new(
        gl: &glow::Context,
        hmd: &Hmd,
        pc: Pc,
        game: GamePicture,
    ) -> Result<Scene, Box<dyn Error>> {
        let menu = Menu::new();
        Ok(Scene {
            pc,
            decoder: Decoder::new()
                .inspect_err(|error| eprintln!("can't start the video chip: {error}"))
                .ok(),
            game,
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
        self.talk_to_the_pc(hmd, frame);
        if let Err(error) = self.show_the_game(gl) {
            eprintln!("can't show the game: {error}");
        }
        let head = place_of(frame.eyes[0].pose);
        self.use_the_eye_distance(frame);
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
                match self.menu.press(&button.name) {
                    Some(Wish::Connect) => self.pc.connect(),
                    Some(Wish::ConnectToAnotherPc) => self.pc.connect_to_another_pc(),
                    Some(Wish::Leave) => self.pc.leave(),
                    None => {}
                }
            }
            hits.push(hit);
        }

        self.window.show(gl, self.menu.svg())?;
        self.window.paint(gl, &hits, frame.seconds)?;
        Ok(())
    }

    /// The lenses can be moved while the HMD is worn, so the distance is measured every frame.
    /// It is rounded the way it is sent, so the PC and this app use the very same number.
    fn use_the_eye_distance(&mut self, frame: &Frame) {
        let [left, right] = [frame.eyes[0].pose.position, frame.eyes[1].pose.position];
        let apart = vec3(right.x - left.x, right.y - left.y, right.z - left.z).length();
        let tenths = eye_distance_in_tenths_of_a_millimetre(apart);
        let eye_distance = eye_distance_from(Some(tenths));
        self.game.use_eye_distance(eye_distance);
        if self.pc.tell_eye_distance(eye_distance) {
            println!("the eyes are {apart} m apart, and {eye_distance} m is used");
            for eye in &frame.eyes {
                println!("an eye is at {:?} and sees {:?}", eye.pose, eye.fov);
            }
        }
    }

    fn talk_to_the_pc(&mut self, hmd: &Hmd, frame: &Frame) {
        let movement = movement_for_the_pc(frame, self.menu.is_open());
        if let Err(error) = self.pc.step(&movement) {
            eprintln!("can't talk to the PC: {error:?}");
        }
        for vibration in self.pc.take_vibrations() {
            if let Err(error) = hmd.buzz(&vibration) {
                eprintln!("can't buzz a controller: {error}");
            }
        }
        self.menu.show_the_pc(self.pc.status(), self.pc.numbers());
    }

    fn show_the_game(&mut self, gl: &glow::Context) -> Result<(), Box<dyn Error>> {
        let frames = self.pc.take_video_frames();
        let frames_lost = self.pc.take_frames_lost();
        if self.pc.status() != PcStatus::Connected {
            self.game.clear();
            return Ok(());
        }
        let Some(decoder) = &mut self.decoder else {
            return Ok(());
        };
        if frames_lost > 0 {
            decoder.a_frame_was_lost();
        }
        for (counter, frame) in frames {
            decoder.add(counter, frame)?;
        }
        self.pc
            .want_a_whole_picture(decoder.wants_a_whole_picture());
        if let Some(picture) = decoder.newest_picture()? {
            self.pc.a_picture_is_shown(picture.head);
            self.game.show(gl, picture)?;
        }
        Ok(())
    }

    /// In a game the PC draws your hands, so ours would only be in the way.
    pub fn shows_controllers(&self) -> bool {
        self.menu.is_open() || !self.game.is_showing()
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
