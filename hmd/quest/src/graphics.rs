//! Starts OpenGL ES, which draws the scene.

use khronos_egl::{self as egl, API as EGL};
use std::error::Error;
use std::ffi::c_void;

// The khronos-egl crate leaves it to us to say which library it needs.
#[link(name = "EGL")]
unsafe extern "C" {}

pub struct Graphics {
    pub gl: glow::Context,
    pub display: egl::Display,
    pub config: egl::Config,
    pub context: egl::Context,
    surface: egl::Surface,
}

impl Graphics {
    pub fn new() -> Result<Graphics, Box<dyn Error>> {
        let display = unsafe { EGL.get_display(egl::DEFAULT_DISPLAY) }.ok_or("no EGL display")?;
        EGL.initialize(display)?;

        let config = EGL
            .choose_first_config(display, &CONFIG_WE_NEED)?
            .ok_or("no OpenGL ES 3 on this device")?;
        let context = EGL.create_context(display, config, None, &OPENGL_ES_3)?;

        // We draw into images from OpenXR, not a window. EGL still wants a surface, so it gets a tiny one.
        let surface = EGL.create_pbuffer_surface(display, config, &TINY_SURFACE)?;
        EGL.make_current(display, Some(surface), Some(surface), Some(context))?;

        let gl = unsafe { glow::Context::from_loader_function(find_gl_function) };
        Ok(Graphics {
            gl,
            display,
            config,
            context,
            surface,
        })
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        let _ = EGL.make_current(self.display, None, None, None);
        let _ = EGL.destroy_surface(self.display, self.surface);
        let _ = EGL.destroy_context(self.display, self.context);
    }
}

fn find_gl_function(name: &str) -> *const c_void {
    match EGL.get_proc_address(name) {
        Some(function) => function as *const c_void,
        None => std::ptr::null(),
    }
}

const CONFIG_WE_NEED: [egl::Int; 13] = [
    egl::RENDERABLE_TYPE,
    egl::OPENGL_ES3_BIT,
    egl::SURFACE_TYPE,
    egl::PBUFFER_BIT,
    egl::RED_SIZE,
    8,
    egl::GREEN_SIZE,
    8,
    egl::BLUE_SIZE,
    8,
    egl::ALPHA_SIZE,
    8,
    egl::NONE,
];
const OPENGL_ES_3: [egl::Int; 3] = [egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE];
const TINY_SURFACE: [egl::Int; 5] = [egl::WIDTH, 16, egl::HEIGHT, 16, egl::NONE];
