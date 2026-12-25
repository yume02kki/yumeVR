//! Shows the game's picture to both eyes, without copying it out of the GPU's memory.
//!
//! The unsafe calls here hand Android's picture to OpenGL. They are sound because the picture
//! and the handle made from it are kept in `Shown` for as long as the texture uses them, and
//! everything runs on the one thread that owns the OpenGL context.

use crate::decoder::DecodedPicture;
use crate::game_screen::GameScreen;
use crate::hmd::{place_of, pose_of};
use crate::shader::Shader;
use glam::{Mat4, Vec4, vec3};
use glow::HasContext;
use ndk::media::image_reader::Image;
use openxr as xr;
use std::error::Error;
use std::ffi::c_void;
use yume_common::{
    DRAWN_EYE_HEIGHT, DRAWN_EYE_WIDTH, EYE_DISTANCE, Eye, Pose, field_of_view, squeeze_for,
};

// These are in the Quest's own libraries, but not in the crates we use.
#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetNativeClientBufferANDROID(hardware_buffer: *const c_void) -> *mut c_void;
    fn eglCreateImageKHR(
        display: *mut c_void,
        context: *mut c_void,
        target: u32,
        buffer: *mut c_void,
        settings: *const i32,
    ) -> *mut c_void;
    fn eglDestroyImageKHR(display: *mut c_void, image: *mut c_void) -> u32;
}
#[link(name = "GLESv2")]
unsafe extern "C" {
    fn glEGLImageTargetTexture2DOES(target: u32, image: *mut c_void);
}

const EGL_NATIVE_BUFFER_ANDROID: u32 = 0x3140;
const EGL_NONE: i32 = 0x3038;
/// A texture whose pixels live in a picture from outside OpenGL.
const OUTSIDE_TEXTURE: u32 = 0x8D65;
/// Left, then right. The PC draws the eyes in this order, side by side.
const EYES: [(Eye, f32); 2] = [(Eye::Left, -1.0), (Eye::Right, 1.0)];

pub struct GamePicture {
    display: *mut c_void,
    texture: glow::Texture,
    shader: Shader,
    screens: Vec<GameScreen>,
    shown: Option<Shown>,
    /// How far apart the PC drew the eyes, in metres.
    eye_distance: f32,
}

struct Shown {
    // Kept only so the texture's pixels stay alive.
    _image: Image,
    handle: *mut c_void,
    head: Pose,
}

impl GamePicture {
    pub fn new(
        gl: &glow::Context,
        session: &xr::Session<xr::OpenGlEs>,
        display: *mut c_void,
    ) -> Result<GamePicture, Box<dyn Error>> {
        let texture = unsafe { gl.create_texture()? };
        unsafe {
            gl.bind_texture(OUTSIDE_TEXTURE, Some(texture));
            for (setting, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(OUTSIDE_TEXTURE, setting, value as i32);
            }
        }
        let mut screens = Vec::new();
        // As big as the game drew the eye, so the sharp middle of the video stays sharp.
        for _ in EYES {
            let screen = GameScreen::new(session, gl, DRAWN_EYE_WIDTH, DRAWN_EYE_HEIGHT)?;
            screens.push(screen);
        }
        Ok(GamePicture {
            display,
            texture,
            shader: Shader::new(
                gl,
                include_str!("game_picture.vert"),
                include_str!("game_picture.frag"),
            )?,
            screens,
            shown: None,
            eye_distance: EYE_DISTANCE,
        })
    }

    /// The PC draws the eyes as far apart as the HMD told it, so the same distance is used here.
    /// Says whether the distance is a new one.
    pub fn use_eye_distance(&mut self, eye_distance: f32) -> bool {
        let is_new = self.eye_distance != eye_distance;
        self.eye_distance = eye_distance;
        is_new
    }

    pub fn is_showing(&self) -> bool {
        self.shown.is_some()
    }

    /// Back to the real room, for when the PC is gone.
    pub fn clear(&mut self) {
        if let Some(old) = self.shown.take() {
            unsafe { eglDestroyImageKHR(self.display, old.handle) };
        }
    }

    pub fn show(
        &mut self,
        gl: &glow::Context,
        picture: DecodedPicture,
    ) -> Result<(), Box<dyn Error>> {
        let buffer = picture.image.hardware_buffer()?;
        let whole = buffer.describe();
        let used = picture.image.crop_rect()?;
        let handle = unsafe {
            let outside = eglGetNativeClientBufferANDROID(buffer.as_ptr().cast());
            eglCreateImageKHR(
                self.display,
                std::ptr::null_mut(),
                EGL_NATIVE_BUFFER_ANDROID,
                outside,
                [EGL_NONE].as_ptr(),
            )
        };
        if handle.is_null() {
            return Err("OpenGL can't use the decoded picture".into());
        }
        unsafe {
            gl.bind_texture(OUTSIDE_TEXTURE, Some(self.texture));
            glEGLImageTargetTexture2DOES(OUTSIDE_TEXTURE, handle);
        }
        self.clear();
        self.shown = Some(Shown {
            _image: picture.image,
            handle,
            head: picture.head,
        });

        // The picture can be bigger than the part that is used, so the edges are measured.
        let eye_width = (used.right - used.left) as f32 / 2.0 / whole.width as f32;
        let left_edge = used.left as f32 / whole.width as f32;
        let top = used.top as f32 / whole.height as f32;
        let height = (used.bottom - used.top) as f32 / whole.height as f32;
        self.shader.start(gl);
        self.shader.set_int(gl, "picture", 0);
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
            gl.active_texture(glow::TEXTURE0);
        }
        for (index, screen) in self.screens.iter_mut().enumerate() {
            let left = left_edge + eye_width * index as f32;
            let part = Vec4::new(left, top, eye_width, height);
            self.shader.set_vec4(gl, "part", part);
            let (across, down) = squeeze_for(EYES[index].0);
            self.shader
                .set_vec4(gl, "across", Vec4::from_array(across.numbers()));
            self.shader
                .set_vec4(gl, "down", Vec4::from_array(down.numbers()));
            screen.start_drawing(gl)?;
            unsafe { gl.draw_arrays(glow::TRIANGLES, 0, 3) };
            screen.finish_drawing()?;
        }
        Ok(())
    }

    /// The Quest moves the picture to where your head is now. It needs to know where the head
    /// was when the PC drew it, and that is what these say. None while there is no picture.
    pub fn eyes(&self) -> Option<Vec<xr::CompositionLayerProjectionView<'_, xr::OpenGlEs>>> {
        let shown = self.shown.as_ref()?;
        let head = place_of(xr::Posef {
            orientation: xr::Quaternionf {
                x: shown.head.rotation.x,
                y: shown.head.rotation.y,
                z: shown.head.rotation.z,
                w: shown.head.rotation.w,
            },
            position: xr::Vector3f {
                x: shown.head.position.x,
                y: shown.head.position.y,
                z: shown.head.position.z,
            },
        });
        let mut eyes = Vec::new();
        for (screen, (eye, side)) in self.screens.iter().zip(EYES) {
            // The PC drew this eye with these same angles.
            let sees = field_of_view(eye);
            let seen = xr::Fovf {
                angle_left: sees.left,
                angle_right: sees.right,
                angle_up: sees.up,
                angle_down: sees.down,
            };
            let from_head = Mat4::from_translation(vec3(side * self.eye_distance / 2.0, 0.0, 0.0));
            eyes.push(screen.picture(pose_of(head * from_head), seen));
        }
        Some(eyes)
    }
}

impl Drop for GamePicture {
    fn drop(&mut self) {
        self.clear();
    }
}
