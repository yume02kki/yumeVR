//! Talks to the HMD through OpenXR.

use crate::controllers::{Controllers, Pointer};
use crate::eye_screen::EyeScreen;
use crate::graphics::Graphics;
use crate::scene::Scene;
use android_activity::AndroidApp;
use glam::{Mat4, Quat, Vec3};
use openxr as xr;
use std::error::Error;

const TWO_EYES: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const HIDE_THE_ROOM: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HmdStatus {
    Waiting,
    Showing,
    Closed,
}

/// One picture to draw: when it shows, and where everything will be at that moment.
pub struct Frame {
    display_time: xr::Time,
    /// Empty while there is nothing to draw.
    pub eyes: Vec<xr::View>,
    pub pointers: Vec<Pointer>,
    pub menu_button_is_held: bool,
}

pub struct Hmd {
    status: HmdStatus,
    eye_screens: Vec<EyeScreen>,
    controllers: Controllers,
    floor: xr::Space,
    frame_waiter: xr::FrameWaiter,
    frame_stream: xr::FrameStream<xr::OpenGlEs>,
    session: xr::Session<xr::OpenGlEs>,
    instance: xr::Instance,
}

impl Hmd {
    pub fn connect(app: &AndroidApp, graphics: &Graphics) -> Result<Hmd, Box<dyn Error>> {
        let instance = create_instance(app)?;
        let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;

        // OpenXR requires this question before a session, even though any Quest runs OpenGL ES 3.
        instance.graphics_requirements::<xr::OpenGlEs>(system)?;
        let (session, frame_waiter, frame_stream) = unsafe {
            instance.create_session(
                system,
                &xr::opengles::SessionCreateInfo::Android {
                    display: graphics.display.as_ptr(),
                    config: graphics.config.as_ptr(),
                    context: graphics.context.as_ptr(),
                },
            )?
        };

        // In STAGE space, height 0 is the real floor.
        let floor =
            session.create_reference_space(xr::ReferenceSpaceType::STAGE, xr::Posef::IDENTITY)?;

        let mut eye_screens = Vec::new();
        for size in instance.enumerate_view_configuration_views(system, TWO_EYES)? {
            eye_screens.push(EyeScreen::new(
                &session,
                &graphics.gl,
                size.recommended_image_rect_width,
                size.recommended_image_rect_height,
            )?);
        }

        Ok(Hmd {
            status: HmdStatus::Waiting,
            eye_screens,
            controllers: Controllers::new(&instance, &session)?,
            floor,
            frame_waiter,
            frame_stream,
            session,
            instance,
        })
    }

    /// OpenXR says when to start and stop drawing, for example when the HMD comes off.
    pub fn update_status(&mut self) -> xr::Result<HmdStatus> {
        let mut buffer = xr::EventDataBuffer::new();
        while let Some(event) = self.instance.poll_event(&mut buffer)? {
            let xr::Event::SessionStateChanged(change) = event else {
                continue;
            };
            println!("HMD is now {:?}", change.state());
            match change.state() {
                xr::SessionState::READY => {
                    self.session.begin(TWO_EYES)?;
                    self.status = HmdStatus::Showing;
                }
                xr::SessionState::STOPPING => {
                    self.session.end()?;
                    self.status = HmdStatus::Waiting;
                }
                xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                    self.status = HmdStatus::Closed;
                }
                _ => {}
            }
        }
        Ok(self.status)
    }

    /// Waits for the HMD's next frame, so the loop runs at its refresh rate.
    pub fn start_frame(&mut self) -> xr::Result<Frame> {
        let state = self.frame_waiter.wait()?;
        let display_time = state.predicted_display_time;
        self.frame_stream.begin()?;

        self.controllers.update(&self.session)?;
        Ok(Frame {
            display_time,
            eyes: if state.should_render {
                self.find_eyes(display_time)?
            } else {
                Vec::new()
            },
            pointers: self
                .controllers
                .pointers(&self.session, &self.floor, display_time)?,
            menu_button_is_held: self.controllers.menu_button_is_held(&self.session)?,
        })
    }

    pub fn finish_frame(
        &mut self,
        gl: &glow::Context,
        frame: &Frame,
        scene: &Scene,
    ) -> xr::Result<()> {
        if frame.eyes.is_empty() {
            return self
                .frame_stream
                .end(frame.display_time, HIDE_THE_ROOM, &[]);
        }

        let mut pictures = Vec::new();
        for (screen, eye) in self.eye_screens.iter_mut().zip(&frame.eyes) {
            screen.draw(gl, scene, eye)?;
            pictures.push(screen.picture(eye));
        }
        let layer = xr::CompositionLayerProjection::new()
            .space(&self.floor)
            .views(&pictures);
        self.frame_stream
            .end(frame.display_time, HIDE_THE_ROOM, &[&layer])
    }

    /// Where each eye will be when the frame shows. Empty while the HMD can't find itself in the room.
    fn find_eyes(&self, display_time: xr::Time) -> xr::Result<Vec<xr::View>> {
        let (flags, views) = self
            .session
            .locate_views(TWO_EYES, display_time, &self.floor)?;
        let known = xr::ViewStateFlags::ORIENTATION_VALID | xr::ViewStateFlags::POSITION_VALID;
        if flags.contains(known) {
            Ok(views)
        } else {
            Ok(Vec::new())
        }
    }
}

/// Turns a position and direction from OpenXR into a matrix.
pub fn place_of(pose: xr::Posef) -> Mat4 {
    let position = pose.position;
    let rotation = pose.orientation;
    Mat4::from_rotation_translation(
        Quat::from_xyzw(rotation.x, rotation.y, rotation.z, rotation.w),
        Vec3::new(position.x, position.y, position.z),
    )
}

fn create_instance(app: &AndroidApp) -> Result<xr::Instance, Box<dyn Error>> {
    let android = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let openxr = unsafe { xr::Entry::load(&android)? };

    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_android_create_instance = true;
    extensions.khr_opengl_es_enable = true;

    let app_info = xr::ApplicationInfo {
        application_name: "yume-quest",
        ..Default::default()
    };
    Ok(openxr.create_instance(&app_info, &extensions, &[], &android)?)
}
