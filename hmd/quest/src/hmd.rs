//! Talks to the HMD through OpenXR.

use crate::eye_screen::EyeScreen;
use crate::graphics::Graphics;
use crate::scene::Scene;
use android_activity::AndroidApp;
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

pub struct Hmd {
    status: HmdStatus,
    eyes: Vec<EyeScreen>,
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

        let mut eyes = Vec::new();
        for size in instance.enumerate_view_configuration_views(system, TWO_EYES)? {
            eyes.push(EyeScreen::new(
                &session,
                &graphics.gl,
                size.recommended_image_rect_width,
                size.recommended_image_rect_height,
            )?);
        }

        Ok(Hmd {
            status: HmdStatus::Waiting,
            eyes,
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

    pub fn draw_frame(&mut self, gl: &glow::Context, scene: &Scene) -> Result<(), Box<dyn Error>> {
        // Waits for the HMD's next frame, so the loop runs at its refresh rate.
        let frame = self.frame_waiter.wait()?;
        let display_time = frame.predicted_display_time;
        self.frame_stream.begin()?;

        let views = if frame.should_render {
            self.find_eyes(display_time)?
        } else {
            Vec::new()
        };
        if views.is_empty() {
            self.frame_stream.end(display_time, HIDE_THE_ROOM, &[])?;
            return Ok(());
        }

        let mut pictures = Vec::new();
        for (eye, view) in self.eyes.iter_mut().zip(&views) {
            eye.draw(gl, scene, view)?;
            pictures.push(eye.picture(view));
        }
        let layer = xr::CompositionLayerProjection::new()
            .space(&self.floor)
            .views(&pictures);
        self.frame_stream
            .end(display_time, HIDE_THE_ROOM, &[&layer])?;
        Ok(())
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
