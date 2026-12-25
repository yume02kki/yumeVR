//! Talks to the HMD through OpenXR.

use crate::controllers::{Controllers, Pointer};
use crate::eye_screen::EyeScreen;
use crate::graphics::Graphics;
use crate::room::Room;
use crate::scene::Scene;
use android_activity::AndroidApp;
use glam::{Mat4, Quat, Vec3};
use openxr as xr;
use std::error::Error;
use yume_common::ControllerState;
use yume_protocol::Vibration;

/// Left and right, like the hands of a Pointer.
const MODELS: [&str; 2] = ["/model_fb/controller/left", "/model_fb/controller/right"];
/// The PC sends this many pictures a second, so the HMD should show as many.
const PC_FRAMES_PER_SECOND: f32 = 90.0;
const TWO_EYES: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
/// The Quest shows the room as a layer of its own, so nothing needs to shine through.
const NOTHING_SHINES_THROUGH: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HmdStatus {
    Waiting,
    Showing,
    Closed,
}

/// One picture to draw: when it shows, and where everything will be at that moment.
pub struct Frame {
    display_time: xr::Time,
    /// How long the frame shows.
    pub seconds: f32,
    /// Empty while there is nothing to draw.
    pub eyes: Vec<xr::View>,
    pub pointers: Vec<Pointer>,
    pub menu_button_is_held: bool,
    /// Where your head will be. None while the HMD can't find itself in the room.
    pub head: Option<xr::Posef>,
    /// What a game reads from each controller. Left, then right.
    pub inputs: [ControllerState; 2],
}

pub struct Hmd {
    status: HmdStatus,
    /// None on an HMD that can't show the room. The menu then floats in the dark.
    room: Option<Room>,
    eye_screens: Vec<EyeScreen>,
    controllers: Controllers,
    floor: xr::Space,
    head: xr::Space,
    /// What the HMD calls itself, such as "Meta Quest 3".
    pub name: String,
    frame_waiter: xr::FrameWaiter,
    frame_stream: xr::FrameStream<xr::OpenGlEs>,
    pub session: xr::Session<xr::OpenGlEs>,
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
        let head =
            session.create_reference_space(xr::ReferenceSpaceType::VIEW, xr::Posef::IDENTITY)?;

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
            room: show_room(&instance, &session),
            eye_screens,
            controllers: Controllers::new(&instance, &session)?,
            floor,
            head,
            name: instance.system_properties(system)?.system_name,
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
            if let xr::Event::DisplayRefreshRateChangedFB(change) = &event {
                let rate = change.to_display_refresh_rate();
                println!("the HMD now shows {rate} pictures a second");
            }
            let xr::Event::SessionStateChanged(change) = event else {
                continue;
            };
            println!("HMD is now {:?}", change.state());
            match change.state() {
                xr::SessionState::READY => {
                    self.session.begin(TWO_EYES)?;
                    self.status = HmdStatus::Showing;
                }
                xr::SessionState::FOCUSED => self.match_the_pc_frame_rate(),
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

    /// A Quest starts at 72 pictures a second, and only listens to this once it is showing.
    fn match_the_pc_frame_rate(&self) {
        if self.instance.exts().fb_display_refresh_rate.is_none() {
            return;
        }
        let offered = self.session.enumerate_display_refresh_rates();
        let shown = self.session.get_display_refresh_rate();
        println!("the HMD shows {shown:?} pictures a second, and can show {offered:?}");
        if let Err(error) = self
            .session
            .request_display_refresh_rate(PC_FRAMES_PER_SECOND)
        {
            eprintln!("the HMD keeps its own refresh rate: {error}");
        }
    }

    /// Waits for the HMD's next frame, so the loop runs at its refresh rate.
    pub fn start_frame(&mut self) -> xr::Result<Frame> {
        let state = self.frame_waiter.wait()?;
        let display_time = state.predicted_display_time;
        self.frame_stream.begin()?;

        self.controllers.update(&self.session)?;
        Ok(Frame {
            display_time,
            seconds: state.predicted_display_period.as_nanos() as f32 / 1e9,
            eyes: if state.should_render {
                self.find_eyes(display_time)?
            } else {
                Vec::new()
            },
            pointers: self
                .controllers
                .pointers(&self.session, &self.floor, display_time)?,
            menu_button_is_held: self.controllers.menu_button_is_held(&self.session)?,
            head: self.find_head(display_time)?,
            inputs: self.controllers.inputs(&self.session)?,
        })
    }

    pub fn buzz(&self, vibration: &Vibration) -> xr::Result<()> {
        self.controllers.buzz(&self.session, vibration)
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
                .end(frame.display_time, NOTHING_SHINES_THROUGH, &[]);
        }

        let mut pictures = Vec::new();
        if scene.shows_controllers() {
            for (screen, eye) in self.eye_screens.iter_mut().zip(&frame.eyes) {
                screen.draw(gl, scene, eye)?;
                pictures.push(screen.picture(eye));
            }
        }
        let window = scene.window.layer(&self.floor);
        let controllers = xr::CompositionLayerProjection::new()
            .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
            .space(&self.floor)
            .views(&pictures);
        let game_eyes = scene.game.eyes();
        let game = game_eyes.as_ref().map(|eyes| {
            xr::CompositionLayerProjection::new()
                .space(&self.floor)
                .views(eyes)
        });

        // From back to front. The game hides the room, so only one of the two is shown.
        let mut layers: Vec<&xr::CompositionLayerBase<xr::OpenGlEs>> = Vec::new();
        match (&game, &self.room) {
            (Some(game), _) => layers.push(game),
            (None, Some(room)) => layers.push(room.layer()),
            (None, None) => {}
        }
        if let Some(window) = &window {
            layers.push(window);
        }
        if !pictures.is_empty() {
            layers.push(&controllers);
        }
        self.frame_stream
            .end(frame.display_time, NOTHING_SHINES_THROUGH, &layers)
    }

    /// The Quest's own 3D model of a controller. None until that controller is on.
    pub fn controller_model(&self, hand: usize) -> xr::Result<Option<Vec<u8>>> {
        if self.instance.exts().fb_render_model.is_none() {
            return Ok(None);
        }
        let wanted = self.instance.string_to_path(MODELS[hand])?;
        // OpenXR wants to be asked for the list before it answers about one model.
        let paths = self.session.enumerate_render_model_paths_fb()?;
        if !paths.contains(&wanted) {
            return Ok(None);
        }
        let files_we_can_read = xr::RenderModelFlagsFB::SUPPORTS_GLTF_2_0_SUBSET_1
            | xr::RenderModelFlagsFB::SUPPORTS_GLTF_2_0_SUBSET_2;
        let model = self
            .session
            .get_render_model_properties_fb(wanted, files_we_can_read)?;
        if model.model_key == xr::RenderModelKeyFB::NULL {
            return Ok(None);
        }
        self.session.load_render_model_fb(model.model_key).map(Some)
    }

    fn find_head(&self, display_time: xr::Time) -> xr::Result<Option<xr::Posef>> {
        let location = self.head.locate(&self.floor, display_time)?;
        let known =
            xr::SpaceLocationFlags::ORIENTATION_VALID | xr::SpaceLocationFlags::POSITION_VALID;
        Ok(location
            .location_flags
            .contains(known)
            .then_some(location.pose))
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

/// The opposite of place_of.
pub fn pose_of(place: Mat4) -> xr::Posef {
    let (_, rotation, position) = place.to_scale_rotation_translation();
    xr::Posef {
        orientation: xr::Quaternionf {
            x: rotation.x,
            y: rotation.y,
            z: rotation.z,
            w: rotation.w,
        },
        position: xr::Vector3f {
            x: position.x,
            y: position.y,
            z: position.z,
        },
    }
}

fn show_room(instance: &xr::Instance, session: &xr::Session<xr::OpenGlEs>) -> Option<Room> {
    instance.exts().fb_passthrough?;
    Room::new(session)
        .inspect_err(|error| eprintln!("can't show the room: {error}"))
        .ok()
}

fn create_instance(app: &AndroidApp) -> Result<xr::Instance, Box<dyn Error>> {
    let android = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let openxr = unsafe { xr::Entry::load(&android)? };

    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_android_create_instance = true;
    extensions.khr_opengl_es_enable = true;

    // The app also works without these two.
    let offered = openxr.enumerate_extensions()?;
    extensions.fb_passthrough = offered.fb_passthrough;
    extensions.fb_render_model = offered.fb_render_model;
    extensions.fb_display_refresh_rate = offered.fb_display_refresh_rate;

    let app_info = xr::ApplicationInfo {
        application_name: "yume-quest",
        ..Default::default()
    };
    Ok(openxr.create_instance(&app_info, &extensions, &[], &android)?)
}
