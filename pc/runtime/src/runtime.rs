use crate::actions::Actions;
use crate::bindings::{
    Binding, Source, Suggestion, choose_profile, parse_binding, readable_name, side_of,
    tracker_poses_in,
};
use crate::frames::{Begun, FrameTiming, Frames, REFRESH_RATE};
use crate::input::{Inputs, Value};
use crate::log::log;
use crate::paths::Paths;
use crate::pose_math::{combine, from_common, to_common};
use crate::spaces::{Device, Origin, Poses, Space, locate};
use crate::swapchains::{
    ExtraLayer, ExtraPlace, LayerView, Swapchain, SwapchainRequest, check_request,
};
use crate::trackers::{
    TRACKER_EXTENSION, TRACKER_PROFILE, TrackerBinding, TrackerPath, persistent_path, role_path,
    role_posed_by, tracker_at,
};
use openxr_sys as xr;
use std::collections::VecDeque;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use yume_common::TrackerRole;
use yume_ipc::{
    Buzz, DEFAULT_ANSWER_WAIT, FrameLayer, FrameView, GameFrame, IpcClient, IpcError, LayerPlace,
    MOST_EXTRA_LAYERS, MOST_VIEWS_IN_A_FRAME, SwapchainInfo, Tracking,
};

pub const RUNTIME_NAME: &str = "yumeVR";
pub const RUNTIME_VERSION: xr::Version = xr::Version::new(0, 1, 0);
pub const API_VERSION: xr::Version = xr::Version::new(1, 1, 58);
pub const OLDEST_API_VERSION: xr::Version = xr::Version::new(1, 0, 0);
pub const VULKAN_EXTENSION: &str = "XR_KHR_vulkan_enable";
pub const VULKAN_EXTENSION_2: &str = "XR_KHR_vulkan_enable2";
pub const REFRESH_RATE_EXTENSION: &str = "XR_FB_display_refresh_rate";
pub const EXTENSIONS: [(&str, u32); 4] = [
    (VULKAN_EXTENSION, xr::KHR_vulkan_enable_SPEC_VERSION),
    (VULKAN_EXTENSION_2, xr::KHR_vulkan_enable2_SPEC_VERSION),
    (
        TRACKER_EXTENSION,
        xr::HTCX_vive_tracker_interaction_SPEC_VERSION,
    ),
    (
        REFRESH_RATE_EXTENSION,
        xr::FB_display_refresh_rate_SPEC_VERSION,
    ),
];
pub const REFRESH_RATES: [f32; 1] = [REFRESH_RATE as f32];
pub const HMD_SYSTEM: u64 = 1;
pub const EYE_COUNT: usize = 2;
/// A game draws an eye bigger than it is sent. The server squeezes it on the way.
pub const EYE_WIDTH: u32 = yume_common::DRAWN_EYE_WIDTH;
pub const EYE_HEIGHT: u32 = yume_common::DRAWN_EYE_HEIGHT;
pub const SYSTEM_NAME: &str = "yumeVR HMD";
pub const MAX_SWAPCHAIN_WIDTH: u32 = EYE_WIDTH * 2;
pub const MAX_SWAPCHAIN_HEIGHT: u32 = EYE_HEIGHT;
pub const MAX_LAYERS: u32 = 1 + MOST_EXTRA_LAYERS as u32;
pub const REFERENCE_SPACES: [xr::ReferenceSpaceType; 4] = [
    xr::ReferenceSpaceType::VIEW,
    xr::ReferenceSpaceType::LOCAL,
    xr::ReferenceSpaceType::STAGE,
    xr::ReferenceSpaceType::LOCAL_FLOOR,
];

const ROTATION_LENGTH_TOLERANCE: f32 = 0.01;
const UNTIMED_BUZZ_MILLIS: u16 = 20;
const NANOS_PER_MILLI: i64 = 1_000_000;

pub struct Runtime {
    socket_path: PathBuf,
    next_handle: u64,
    instance: Option<Instance>,
}

struct Instance {
    handle: u64,
    server: Option<IpcClient>,
    tracking: Tracking,
    server_is_answering: bool,
    suggestions: Vec<Suggestion>,
    session: Option<Session>,
    paths: Paths,
    actions: Actions,
    events: VecDeque<StateChange>,
}

struct Session {
    handle: u64,
    spaces: Vec<Space>,
    swapchains: Vec<Swapchain>,
    action_sets_attached: bool,
    bindings: Vec<Binding>,
    tracker_poses: Vec<TrackerBinding>,
    trackers_seen: usize,
    profile: Option<String>,
    profile_change_unread: bool,
    inputs: Inputs,
    state: xr::SessionState,
    running: bool,
    frames: Frames,
    frames_ended: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateChange {
    pub session: u64,
    pub state: xr::SessionState,
}

#[derive(Debug, PartialEq)]
pub enum Synced {
    Focused,
    NotFocused,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextFrame {
    pub timing: FrameTiming,
    pub should_render: bool,
}

impl Instance {
    fn session(&mut self, session: u64) -> Result<&mut Session, xr::Result> {
        match &mut self.session {
            Some(existing) if existing.handle == session => Ok(existing),
            _ => Err(xr::Result::ERROR_HANDLE_INVALID),
        }
    }

    fn space(&self, space: u64) -> Result<Space, xr::Result> {
        let Some(session) = &self.session else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let Some(found) = session.spaces.iter().find(|known| known.handle == space) else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let mut found = *found;
        if let Origin::Action { action, device } = found.origin
            && let Some(device) = device_posing_for(session, action, device)
        {
            found.origin = Origin::Device(device);
        }
        Ok(found)
    }

    fn eye_distance(&self) -> f32 {
        self.tracking.eye_distance
    }

    fn poses(&self) -> Poses {
        Poses {
            head: self.tracking.head.map(from_common),
            left_hand: self.tracking.left.pose.map(from_common),
            right_hand: self.tracking.right.pose.map(from_common),
            trackers: self.tracking.trackers,
        }
    }

    fn device_from_path(&self, path: u64) -> Result<Option<Device>, xr::Result> {
        if path == 0 {
            return Ok(None);
        }
        let text = self.paths.text_of(path)?;
        if let Some(side) = side_of(text) {
            return Ok(Some(Device::Hand(side)));
        }
        match tracker_at(text) {
            Some(TrackerPath::Tracker(role)) => Ok(Some(Device::Tracker(role))),
            Some(TrackerPath::RoleWithoutATracker) => Ok(Some(Device::TrackerWeDoNotHave)),
            None => Err(xr::Result::ERROR_PATH_UNSUPPORTED),
        }
    }

    fn tracker_profile(&self, role: TrackerRole) -> Option<String> {
        let session = self.session.as_ref()?;
        let is_bound = session
            .tracker_poses
            .iter()
            .any(|binding| binding.role == role);
        match is_bound && self.tracking.trackers.of(role).is_some() {
            true => Some(String::from(TRACKER_PROFILE)),
            false => None,
        }
    }

    fn tracker_is_posing(&self, action: u64, device: Device) -> bool {
        let Device::Tracker(role) = device else {
            return false;
        };
        let Some(session) = &self.session else {
            return false;
        };
        let is_bound = session
            .tracker_poses
            .iter()
            .any(|binding| binding.action == action && binding.role == role);
        is_bound && self.tracking.trackers.of(role).is_some()
    }

    fn swapchain(&mut self, swapchain: u64) -> Result<&mut Swapchain, xr::Result> {
        let Some(session) = &mut self.session else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let found = session
            .swapchains
            .iter_mut()
            .find(|known| known.handle == swapchain);
        match found {
            Some(found) => Ok(found),
            None => Err(xr::Result::ERROR_HANDLE_INVALID),
        }
    }

    fn tell_the_server(&mut self, told: Result<(), IpcError>) -> Result<(), xr::Result> {
        match told {
            Ok(()) => Ok(()),
            Err(error) => {
                if self.server_is_answering {
                    log(&format!("yume-server stopped listening: {error:?}"));
                }
                self.server_is_answering = false;
                Err(xr::Result::ERROR_RUNTIME_FAILURE)
            }
        }
    }

    fn frame_for_the_server(
        &mut self,
        views: &[LayerView],
        extra: &[ExtraLayer],
    ) -> Result<GameFrame, xr::Result> {
        let mut frame = GameFrame {
            head: self.tracking.head,
            views: Vec::new(),
            layers: Vec::new(),
        };
        for view in views {
            frame.views.push(self.view_for_the_server(view)?);
        }
        for layer in extra {
            let view = self.view_for_the_server(&layer.view)?;
            let Some(place) = self.place_for_the_server(layer.place)? else {
                continue;
            };
            frame.layers.push(FrameLayer {
                view,
                alpha: layer.alpha,
                place,
            });
        }
        Ok(frame)
    }

    fn view_for_the_server(&mut self, view: &LayerView) -> Result<FrameView, xr::Result> {
        let swapchain = self.swapchain(view.swapchain)?;
        swapchain.check_layer_view(view)?;
        let Some(image) = swapchain.last_released() else {
            return Err(xr::Result::ERROR_LAYER_INVALID);
        };
        Ok(FrameView {
            swapchain: view.swapchain,
            image,
            layer: view.layer,
            x: view.x as u32,
            y: view.y as u32,
            width: view.width as u32,
            height: view.height as u32,
        })
    }

    fn place_for_the_server(&self, place: ExtraPlace) -> Result<Option<LayerPlace>, xr::Result> {
        let (space, pose, width, height, seen_by) = match place {
            ExtraPlace::WholeEye(eye) => return Ok(Some(LayerPlace::WholeEye(eye))),
            ExtraPlace::Quad {
                space,
                pose,
                width,
                height,
                seen_by,
            } => (space, pose, width, height, seen_by),
        };
        check_rotation(pose)?;
        let mut quad = self.space(space)?;
        quad.offset = combine(quad.offset, pose);
        let seen_from_the_head = locate(&quad, &eye_space(0.0), &self.poses());
        Ok(seen_from_the_head.map(|pose| LayerPlace::Quad {
            seen_from_the_head: to_common(pose),
            width,
            height,
            seen_by,
        }))
    }

    fn ask_where_everything_is(&mut self) {
        let Some(server) = &mut self.server else {
            return;
        };
        match server.tracking() {
            Ok(tracking) => {
                self.tracking = tracking;
                self.server_is_answering = true;
            }
            Err(error) => {
                if self.server_is_answering {
                    log(&format!("yume-server stopped answering: {error:?}"));
                }
                self.tracking = Tracking::NOTHING;
                self.server_is_answering = false;
            }
        }
        if self.tracking.game_should_stop {
            self.ask_the_game_to_stop();
        }
    }

    fn ask_the_game_to_stop(&mut self) {
        let is_focused = match &self.session {
            Some(session) => session.running && session.state == xr::SessionState::FOCUSED,
            None => false,
        };
        if !is_focused {
            return;
        }
        log("the menu asked the game to stop");
        self.move_session_through(&[
            xr::SessionState::VISIBLE,
            xr::SessionState::SYNCHRONIZED,
            xr::SessionState::STOPPING,
        ]);
    }

    fn running_session(&mut self, session: u64) -> Result<&mut Session, xr::Result> {
        let session = self.session(session)?;
        if !session.running {
            return Err(xr::Result::ERROR_SESSION_NOT_RUNNING);
        }
        Ok(session)
    }

    fn move_session_through(&mut self, states: &[xr::SessionState]) {
        let Some(session) = &mut self.session else {
            return;
        };
        for state in states {
            session.state = *state;
            self.events.push_back(StateChange {
                session: session.handle,
                state: *state,
            });
        }
    }
}

impl Runtime {
    pub fn new(socket_path: PathBuf) -> Runtime {
        Runtime {
            socket_path,
            next_handle: 1,
            instance: None,
        }
    }

    pub fn create_instance(
        &mut self,
        api_version: xr::Version,
        extensions: &[String],
    ) -> Result<u64, xr::Result> {
        if self.instance.is_some() {
            return Err(xr::Result::ERROR_LIMIT_REACHED);
        }
        if api_version.major() != API_VERSION.major() || api_version.minor() > API_VERSION.minor() {
            return Err(xr::Result::ERROR_API_VERSION_UNSUPPORTED);
        }
        for extension in extensions {
            let is_built = EXTENSIONS.iter().any(|(name, _)| name == extension);
            if !is_built {
                log(&format!(
                    "the game asked for {extension}, which is not built"
                ));
                return Err(xr::Result::ERROR_EXTENSION_NOT_PRESENT);
            }
        }
        let handle = self.new_handle();
        self.instance = Some(Instance {
            handle,
            server: None,
            tracking: Tracking::NOTHING,
            suggestions: Vec::new(),
            server_is_answering: true,
            session: None,
            paths: Paths::default(),
            actions: Actions::default(),
            events: VecDeque::new(),
        });
        log("instance created");
        Ok(handle)
    }

    pub fn destroy_instance(&mut self, instance: u64) -> Result<(), xr::Result> {
        self.check_instance(instance)?;
        self.instance = None;
        log("instance destroyed");
        Ok(())
    }

    pub fn check_instance(&self, instance: u64) -> Result<(), xr::Result> {
        match &self.instance {
            Some(existing) if existing.handle == instance => Ok(()),
            _ => Err(xr::Result::ERROR_HANDLE_INVALID),
        }
    }

    pub fn check_system(&self, instance: u64, system: u64) -> Result<(), xr::Result> {
        self.check_instance(instance)?;
        if system != HMD_SYSTEM {
            return Err(xr::Result::ERROR_SYSTEM_INVALID);
        }
        Ok(())
    }

    pub fn get_system(
        &mut self,
        instance: u64,
        form_factor: xr::FormFactor,
    ) -> Result<u64, xr::Result> {
        self.check_instance(instance)?;
        if form_factor != xr::FormFactor::HEAD_MOUNTED_DISPLAY {
            return Err(xr::Result::ERROR_FORM_FACTOR_UNSUPPORTED);
        }
        let server = match IpcClient::connect(&self.socket_path, DEFAULT_ANSWER_WAIT) {
            Ok(server) => server,
            Err(error) => {
                let socket = self.socket_path.display();
                log(&format!(
                    "yume-server is not answering at {socket}: {error:?}"
                ));
                return Err(xr::Result::ERROR_FORM_FACTOR_UNAVAILABLE);
            }
        };
        if let Some(existing) = &mut self.instance {
            existing.server = Some(server);
        }
        Ok(HMD_SYSTEM)
    }

    pub fn create_session(
        &mut self,
        instance: u64,
        system: u64,
        has_vulkan_binding: bool,
    ) -> Result<u64, xr::Result> {
        self.check_system(instance, system)?;
        if !has_vulkan_binding {
            log("the game gave no Vulkan device for the session");
            return Err(xr::Result::ERROR_GRAPHICS_DEVICE_INVALID);
        }
        let handle = self.new_handle();
        let Some(existing) = &mut self.instance else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        if existing.session.is_some() {
            return Err(xr::Result::ERROR_LIMIT_REACHED);
        }
        let Some(server) = &mut existing.server else {
            log("the game opened a session before asking for the HMD");
            return Err(xr::Result::ERROR_SYSTEM_INVALID);
        };
        let tracking = server.tracking();
        if let Ok(tracking) = tracking {
            existing.tracking = tracking;
        }
        match tracking.map(|tracking| tracking.head) {
            Ok(Some(head)) => {
                let position = head.position;
                log(&format!(
                    "session opened; the head is at x {:.2} y {:.2} z {:.2}",
                    position.x, position.y, position.z
                ));
            }
            Ok(None) => log("session opened; no HMD is being tracked yet"),
            Err(error) => {
                log(&format!("yume-server stopped answering: {error:?}"));
                return Err(xr::Result::ERROR_RUNTIME_FAILURE);
            }
        }
        existing.session = Some(Session {
            handle,
            spaces: Vec::new(),
            swapchains: Vec::new(),
            action_sets_attached: false,
            bindings: Vec::new(),
            tracker_poses: Vec::new(),
            trackers_seen: 0,
            profile: None,
            profile_change_unread: false,
            inputs: Inputs::default(),
            state: xr::SessionState::UNKNOWN,
            running: false,
            frames: Frames::default(),
            frames_ended: 0,
        });
        existing.move_session_through(&[xr::SessionState::IDLE, xr::SessionState::READY]);
        Ok(handle)
    }

    pub fn destroy_session(&mut self, session: u64) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        let frames_ended = instance.session(session)?.frames_ended;
        instance.session = None;
        instance.events.retain(|event| event.session != session);
        log(&format!("session closed after {frames_ended} frames"));
        Ok(())
    }

    pub fn poll_event(&mut self, instance: u64) -> Result<Option<StateChange>, xr::Result> {
        Ok(self.checked_instance(instance)?.events.pop_front())
    }

    pub fn begin_session(
        &mut self,
        session: u64,
        view_configuration: xr::ViewConfigurationType,
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        let existing = instance.session(session)?;
        if view_configuration != xr::ViewConfigurationType::PRIMARY_STEREO {
            return Err(xr::Result::ERROR_VIEW_CONFIGURATION_TYPE_UNSUPPORTED);
        }
        if existing.running {
            return Err(xr::Result::ERROR_SESSION_RUNNING);
        }
        if existing.state != xr::SessionState::READY {
            return Err(xr::Result::ERROR_SESSION_NOT_READY);
        }
        existing.running = true;
        instance.move_session_through(&[
            xr::SessionState::SYNCHRONIZED,
            xr::SessionState::VISIBLE,
            xr::SessionState::FOCUSED,
        ]);
        log("session begun");
        Ok(())
    }

    pub fn request_exit_session(&mut self, session: u64) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        let existing = instance.running_session(session)?;
        if existing.state != xr::SessionState::FOCUSED {
            return Ok(());
        }
        instance.move_session_through(&[
            xr::SessionState::VISIBLE,
            xr::SessionState::SYNCHRONIZED,
            xr::SessionState::STOPPING,
        ]);
        Ok(())
    }

    pub fn end_session(&mut self, session: u64) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        let existing = instance.running_session(session)?;
        if existing.state != xr::SessionState::STOPPING {
            return Err(xr::Result::ERROR_SESSION_NOT_STOPPING);
        }
        existing.running = false;
        existing.frames = Frames::default();
        log("session ended");
        instance.move_session_through(&[xr::SessionState::IDLE, xr::SessionState::EXITING]);
        Ok(())
    }

    pub fn wait_frame(&mut self, session: u64, now_nanos: i64) -> Result<NextFrame, xr::Result> {
        let session = self.only_instance()?.running_session(session)?;
        let visible = session.state == xr::SessionState::VISIBLE;
        let focused = session.state == xr::SessionState::FOCUSED;
        Ok(NextFrame {
            timing: session.frames.wait(now_nanos),
            should_render: visible || focused,
        })
    }

    pub fn begin_frame(&mut self, session: u64) -> Result<Begun, xr::Result> {
        let session = self.only_instance()?.running_session(session)?;
        session.frames.begin()
    }

    pub fn end_frame(
        &mut self,
        session: u64,
        blend_mode: xr::EnvironmentBlendMode,
        views: &[LayerView],
        extra: &[ExtraLayer],
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        instance.running_session(session)?;
        if blend_mode != xr::EnvironmentBlendMode::OPAQUE {
            return Err(xr::Result::ERROR_ENVIRONMENT_BLEND_MODE_UNSUPPORTED);
        }
        if views.len() > MOST_VIEWS_IN_A_FRAME || extra.len() > MOST_EXTRA_LAYERS {
            return Err(xr::Result::ERROR_LAYER_LIMIT_EXCEEDED);
        }
        let frame = instance.frame_for_the_server(views, extra)?;
        let session = instance.running_session(session)?;
        session.frames.end()?;
        session.frames_ended += 1;
        if let Some(server) = &mut instance.server {
            let told = server.end_frame(frame);
            let _ = instance.tell_the_server(told);
        }
        Ok(())
    }

    pub fn share_swapchain(
        &mut self,
        swapchain: u64,
        memory_size: u64,
        memory_type: u32,
        images: &[OwnedFd],
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        let known = instance.swapchain(swapchain)?;
        let info = SwapchainInfo {
            handle: swapchain,
            width: known.width,
            height: known.height,
            layers: known.layers,
            vulkan_format: known.format as u32,
            memory_size,
            memory_type,
        };
        let mut borrowed = Vec::new();
        for image in images {
            borrowed.push(image.as_fd());
        }
        let Some(server) = &mut instance.server else {
            return Err(xr::Result::ERROR_RUNTIME_FAILURE);
        };
        let told = server.share_swapchain(info, &borrowed);
        instance.tell_the_server(told)
    }

    pub fn create_swapchain(
        &mut self,
        session: u64,
        request: &SwapchainRequest,
    ) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let session = self.only_instance()?.session(session)?;
        check_request(request)?;
        session.swapchains.push(Swapchain::new(handle, request));
        Ok(handle)
    }

    pub fn destroy_swapchain(&mut self, swapchain: u64) -> Result<(), xr::Result> {
        let Some(session) = &mut self.only_instance()?.session else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let found = session
            .swapchains
            .iter()
            .position(|known| known.handle == swapchain);
        let Some(index) = found else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        session.swapchains.remove(index);
        let instance = self.only_instance()?;
        if let Some(server) = &mut instance.server {
            let told = server.forget_swapchain(swapchain);
            let _ = instance.tell_the_server(told);
        }
        Ok(())
    }

    pub fn check_swapchain(&mut self, swapchain: u64) -> Result<(), xr::Result> {
        self.only_instance()?.swapchain(swapchain)?;
        Ok(())
    }

    pub fn acquire_image(&mut self, swapchain: u64) -> Result<u32, xr::Result> {
        self.only_instance()?.swapchain(swapchain)?.acquire()
    }

    pub fn wait_for_image(&mut self, swapchain: u64) -> Result<u32, xr::Result> {
        self.only_instance()?.swapchain(swapchain)?.wait()
    }

    pub fn release_image(&mut self, swapchain: u64) -> Result<u32, xr::Result> {
        self.only_instance()?.swapchain(swapchain)?.release()
    }

    pub fn check_session(&mut self, session: u64) -> Result<(), xr::Result> {
        self.only_instance()?.session(session)?;
        Ok(())
    }

    pub fn play_area_size(
        &mut self,
        session: u64,
        kind: xr::ReferenceSpaceType,
    ) -> Result<Option<xr::Extent2Df>, xr::Result> {
        self.check_session(session)?;
        if !REFERENCE_SPACES.contains(&kind) {
            return Err(xr::Result::ERROR_REFERENCE_SPACE_UNSUPPORTED);
        }
        Ok(None)
    }

    pub fn request_refresh_rate(&mut self, session: u64, rate: f32) -> Result<(), xr::Result> {
        self.check_session(session)?;
        if rate != 0.0 && !REFRESH_RATES.contains(&rate) {
            return Err(xr::Result::ERROR_DISPLAY_REFRESH_RATE_UNSUPPORTED_FB);
        }
        Ok(())
    }

    pub fn create_reference_space(
        &mut self,
        session: u64,
        kind: xr::ReferenceSpaceType,
        offset: xr::Posef,
    ) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let session = self.only_instance()?.session(session)?;
        if !REFERENCE_SPACES.contains(&kind) {
            return Err(xr::Result::ERROR_REFERENCE_SPACE_UNSUPPORTED);
        }
        check_rotation(offset)?;
        let origin = if kind == xr::ReferenceSpaceType::VIEW {
            Origin::Head
        } else {
            Origin::Local
        };
        session.spaces.push(Space {
            handle,
            origin,
            offset,
        });
        Ok(handle)
    }

    pub fn create_action_space(
        &mut self,
        session: u64,
        action: u64,
        hand_path: u64,
        offset: xr::Posef,
    ) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let instance = self.only_instance()?;
        instance.session(session)?;
        let device = instance.device_from_path(hand_path)?;
        if instance.actions.kind_of(action)? != xr::ActionType::POSE_INPUT {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        check_rotation(offset)?;
        instance.session(session)?.spaces.push(Space {
            handle,
            origin: Origin::Action { action, device },
            offset,
        });
        Ok(handle)
    }

    pub fn destroy_space(&mut self, space: u64) -> Result<(), xr::Result> {
        let Some(session) = &mut self.only_instance()?.session else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let found = session
            .spaces
            .iter()
            .position(|known| known.handle == space);
        let Some(index) = found else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        session.spaces.remove(index);
        Ok(())
    }

    pub fn update_head(&mut self, session: u64) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        instance.session(session)?;
        instance.ask_where_everything_is();
        Ok(())
    }

    pub fn locate_space(&mut self, space: u64, base: u64) -> Result<Option<xr::Posef>, xr::Result> {
        let instance = self.only_instance()?;
        let space = instance.space(space)?;
        let base = instance.space(base)?;
        Ok(locate(&space, &base, &instance.poses()))
    }

    pub fn locate_views(
        &mut self,
        session: u64,
        view_configuration: xr::ViewConfigurationType,
        base: u64,
    ) -> Result<Option<[xr::Posef; EYE_COUNT]>, xr::Result> {
        let instance = self.only_instance()?;
        instance.session(session)?;
        if view_configuration != xr::ViewConfigurationType::PRIMARY_STEREO {
            return Err(xr::Result::ERROR_VIEW_CONFIGURATION_TYPE_UNSUPPORTED);
        }
        let base = instance.space(base)?;
        let poses = instance.poses();
        let half = instance.eye_distance() / 2.0;
        let left = locate(&eye_space(-half), &base, &poses);
        let right = locate(&eye_space(half), &base, &poses);
        match (left, right) {
            (Some(left), Some(right)) => Ok(Some([left, right])),
            _ => Ok(None),
        }
    }

    pub fn string_to_path(&mut self, instance: u64, text: &str) -> Result<u64, xr::Result> {
        self.checked_instance(instance)?.paths.number_for(text)
    }

    pub fn path_to_string(&mut self, instance: u64, path: u64) -> Result<String, xr::Result> {
        let text = self.checked_instance(instance)?.paths.text_of(path)?;
        Ok(String::from(text))
    }

    pub fn create_action_set(&mut self, instance: u64, name: &str) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let instance = self.checked_instance(instance)?;
        instance.actions.add_set(handle, name)?;
        Ok(handle)
    }

    pub fn destroy_action_set(&mut self, set: u64) -> Result<(), xr::Result> {
        self.only_instance()?.actions.remove_set(set)
    }

    pub fn create_action(
        &mut self,
        set: u64,
        name: &str,
        kind: xr::ActionType,
    ) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let instance = self.only_instance()?;
        instance.actions.add_action(set, handle, name, kind)?;
        Ok(handle)
    }

    pub fn destroy_action(&mut self, action: u64) -> Result<(), xr::Result> {
        self.only_instance()?.actions.remove_action(action)
    }

    pub fn suggest_bindings(
        &mut self,
        instance: u64,
        profile: u64,
        suggested: &[(u64, u64)],
    ) -> Result<(), xr::Result> {
        let instance = self.checked_instance(instance)?;
        let profile = String::from(instance.paths.text_of(profile)?);
        let mut bindings = Vec::new();
        let mut tracker_poses = Vec::new();
        for (action, path) in suggested {
            instance.actions.kind_of(*action)?;
            let path = instance.paths.text_of(*path)?;
            if let Some((side, source)) = parse_binding(path) {
                bindings.push(Binding {
                    action: *action,
                    path: String::from(path),
                    side,
                    source,
                });
            }
            if let Some(role) = role_posed_by(path) {
                tracker_poses.push(TrackerBinding {
                    action: *action,
                    role,
                    path: String::from(path),
                });
            }
        }
        instance
            .suggestions
            .retain(|suggestion| suggestion.profile != profile);
        instance.suggestions.push(Suggestion {
            profile,
            bindings,
            tracker_poses,
        });
        Ok(())
    }

    pub fn attach_action_sets(&mut self, session: u64, sets: &[u64]) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        if instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSETS_ALREADY_ATTACHED);
        }
        if sets.is_empty() {
            return Err(xr::Result::ERROR_VALIDATION_FAILURE);
        }
        for set in sets {
            if !instance.actions.has_set(*set) {
                return Err(xr::Result::ERROR_HANDLE_INVALID);
            }
        }
        let chosen = choose_profile(&instance.suggestions).cloned();
        let tracker_poses = tracker_poses_in(&instance.suggestions);
        let session = instance.session(session)?;
        session.action_sets_attached = true;
        if !tracker_poses.is_empty() {
            log("body trackers act as vive trackers");
        }
        session.tracker_poses = tracker_poses;
        if let Some(chosen) = chosen {
            log(&format!("controllers act as {}", chosen.profile));
            session.bindings = chosen.bindings;
            session.profile = Some(chosen.profile);
            session.profile_change_unread = true;
        }
        Ok(())
    }

    pub fn poll_profile_change(&mut self, instance: u64) -> Result<Option<u64>, xr::Result> {
        let Some(session) = &mut self.checked_instance(instance)?.session else {
            return Ok(None);
        };
        if !session.profile_change_unread {
            return Ok(None);
        }
        session.profile_change_unread = false;
        Ok(Some(session.handle))
    }

    pub fn current_profile(&mut self, session: u64, hand_path: u64) -> Result<u64, xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        let profile = match instance.device_from_path(hand_path)? {
            Some(Device::Hand(_)) => instance.session(session)?.profile.clone(),
            Some(Device::Tracker(role)) => instance.tracker_profile(role),
            Some(Device::TrackerWeDoNotHave) | None => None,
        };
        match profile {
            Some(profile) => instance.paths.number_for(&profile),
            None => Ok(0),
        }
    }

    pub fn tracker_paths(&mut self, instance: u64) -> Result<Vec<(u64, u64)>, xr::Result> {
        let instance = self.checked_instance(instance)?;
        let mut paths = Vec::new();
        for role in TrackerRole::ALL {
            if instance.tracking.trackers.of(role).is_none() {
                continue;
            }
            let lasting = instance.paths.number_for(&persistent_path(role))?;
            let by_role = instance.paths.number_for(&role_path(role))?;
            paths.push((lasting, by_role));
        }
        Ok(paths)
    }

    pub fn sync_actions(&mut self, session: u64, now_nanos: i64) -> Result<Synced, xr::Result> {
        let instance = self.only_instance()?;
        let tracking = instance.tracking;
        let actions = &instance.actions;
        let session = match &mut instance.session {
            Some(existing) if existing.handle == session => existing,
            _ => return Err(xr::Result::ERROR_HANDLE_INVALID),
        };
        if !session.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        if tracking.trackers.count() != session.trackers_seen {
            session.trackers_seen = tracking.trackers.count();
            session.profile_change_unread = true;
        }
        if session.state != xr::SessionState::FOCUSED {
            session.inputs.release_everything();
            return Ok(Synced::NotFocused);
        }
        session
            .inputs
            .sync(&session.bindings, actions, &tracking, now_nanos);
        Ok(Synced::Focused)
    }

    pub fn action_value(
        &mut self,
        session: u64,
        action: u64,
        wanted: xr::ActionType,
        hand_path: u64,
    ) -> Result<Value, xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        if instance.actions.kind_of(action)? != wanted {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        let side = match instance.device_from_path(hand_path)? {
            None => None,
            Some(Device::Hand(side)) => Some(side),
            Some(tracker) => {
                return Ok(Value {
                    active: instance.tracker_is_posing(action, tracker),
                    ..Value::default()
                });
            }
        };
        Ok(instance.session(session)?.inputs.value(action, side))
    }

    pub fn vibrate(
        &mut self,
        session: u64,
        action: u64,
        hand_path: u64,
        strength: f32,
        length_nanos: i64,
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        if instance.actions.kind_of(action)? != xr::ActionType::VIBRATION_OUTPUT {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        let wanted_side = match instance.device_from_path(hand_path)? {
            None => None,
            Some(Device::Hand(side)) => Some(side),
            Some(_) => return Ok(()),
        };
        let mut sides = Vec::new();
        for binding in &instance.session(session)?.bindings {
            let is_this_buzz = binding.action == action && binding.source == Source::Vibration;
            let is_wanted = wanted_side.is_none() || wanted_side == Some(binding.side);
            if is_this_buzz && is_wanted && !sides.contains(&binding.side) {
                sides.push(binding.side);
            }
        }
        for side in sides {
            let buzz = Buzz {
                side,
                strength: strength.clamp(0.0, 1.0),
                length_millis: buzz_millis(length_nanos),
            };
            if let Some(server) = &mut instance.server {
                let told = server.vibrate(buzz);
                let _ = instance.tell_the_server(told);
            }
        }
        Ok(())
    }

    pub fn stop_vibrating(
        &mut self,
        session: u64,
        action: u64,
        hand_path: u64,
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        if instance.actions.kind_of(action)? != xr::ActionType::VIBRATION_OUTPUT {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        instance.device_from_path(hand_path)?;
        Ok(())
    }

    pub fn bound_sources(&mut self, session: u64, action: u64) -> Result<Vec<u64>, xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        instance.actions.kind_of(action)?;
        let mut texts = Vec::new();
        for binding in &instance.session(session)?.bindings {
            if binding.action == action {
                texts.push(binding.path.clone());
            }
        }
        for binding in &instance.session(session)?.tracker_poses {
            if binding.action == action {
                texts.push(binding.path.clone());
            }
        }
        let mut sources = Vec::new();
        for text in texts {
            sources.push(instance.paths.number_for(&text)?);
        }
        Ok(sources)
    }

    pub fn source_name(&mut self, session: u64, source: u64) -> Result<String, xr::Result> {
        let instance = self.only_instance()?;
        instance.session(session)?;
        Ok(readable_name(instance.paths.text_of(source)?))
    }

    fn only_instance(&mut self) -> Result<&mut Instance, xr::Result> {
        match &mut self.instance {
            Some(existing) => Ok(existing),
            None => Err(xr::Result::ERROR_HANDLE_INVALID),
        }
    }

    fn checked_instance(&mut self, instance: u64) -> Result<&mut Instance, xr::Result> {
        self.check_instance(instance)?;
        self.only_instance()
    }

    fn new_handle(&mut self) -> u64 {
        let handle = self.next_handle;
        self.next_handle += 1;
        handle
    }
}

fn device_posing_for(session: &Session, action: u64, wanted: Option<Device>) -> Option<Device> {
    for binding in &session.bindings {
        let device = Device::Hand(binding.side);
        let is_this_pose = binding.action == action && binding.source == Source::Pose;
        let is_wanted = wanted.is_none() || wanted == Some(device);
        if is_this_pose && is_wanted {
            return Some(device);
        }
    }
    for binding in &session.tracker_poses {
        let device = Device::Tracker(binding.role);
        let is_wanted = wanted.is_none() || wanted == Some(device);
        if binding.action == action && is_wanted {
            return Some(device);
        }
    }
    None
}

fn buzz_millis(length_nanos: i64) -> u16 {
    if length_nanos <= 0 {
        return UNTIMED_BUZZ_MILLIS;
    }
    let millis = length_nanos / NANOS_PER_MILLI;
    millis.clamp(1, u16::MAX as i64) as u16
}

fn eye_space(sideways: f32) -> Space {
    let mut offset = xr::Posef::IDENTITY;
    offset.position.x = sideways;
    Space {
        handle: 0,
        origin: Origin::Head,
        offset,
    }
}

fn check_rotation(pose: xr::Posef) -> Result<(), xr::Result> {
    let rotation = pose.orientation;
    let length_squared = rotation.x * rotation.x
        + rotation.y * rotation.y
        + rotation.z * rotation.z
        + rotation.w * rotation.w;
    let error = (length_squared - 1.0).abs();
    if error.is_nan() || error > ROTATION_LENGTH_TOLERANCE {
        return Err(xr::Result::ERROR_POSE_INVALID);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose_math::test_poses::{assert_close, at, facing_left_at};
    use crate::swapchains::test_requests::{EYE_SIZED, whole_image_of};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::sleep;
    use std::time::Duration;
    use yume_common::{EYE_DISTANCE, Eye};
    use yume_common::{Pose, Position, Rotation};
    use yume_ipc::{IpcServer, LayerAlpha, SeenBy};

    const NO_SUCH_HANDLE: u64 = 999;
    const HMD: xr::FormFactor = xr::FormFactor::HEAD_MOUNTED_DISPLAY;

    static NEXT_SOCKET_NUMBER: AtomicUsize = AtomicUsize::new(0);

    fn unused_socket_path() -> PathBuf {
        let number = NEXT_SOCKET_NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("yume-runtime-test-{}-{number}.sock", std::process::id());
        std::env::temp_dir().join(name)
    }

    fn vulkan() -> Vec<String> {
        vec![String::from(VULKAN_EXTENSION)]
    }

    fn runtime_without_a_server() -> Runtime {
        Runtime::new(unused_socket_path())
    }

    fn with_a_server(test: fn(&mut Runtime)) {
        with_the_head_at(Some(Pose::IDENTITY), test);
    }

    fn with_the_head_at(head: Option<Pose>, test: fn(&mut Runtime)) {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let running = std::thread::spawn(move || {
            test(&mut Runtime::new(socket_path));
        });
        while !running.is_finished() {
            server.answer_requests(&yume_ipc::Tracking::head_only(head));
            sleep(Duration::from_millis(1));
        }
        running.join().unwrap();
    }

    #[test]
    fn an_instance_can_be_created_and_destroyed() {
        let mut runtime = runtime_without_a_server();

        let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();

        assert_eq!(runtime.check_instance(instance), Ok(()));
        assert_eq!(runtime.destroy_instance(instance), Ok(()));
        assert_eq!(
            runtime.check_instance(instance),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn a_bad_instance_handle_is_an_error() {
        let mut runtime = runtime_without_a_server();
        runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_eq!(
            runtime.check_instance(NO_SUCH_HANDLE),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
        assert_eq!(
            runtime.destroy_instance(NO_SUCH_HANDLE),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
        assert_eq!(
            runtime.get_system(NO_SUCH_HANDLE, HMD),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn a_handle_from_a_destroyed_instance_is_never_valid_again() {
        let mut runtime = runtime_without_a_server();
        let first = runtime.create_instance(API_VERSION, &[]).unwrap();
        runtime.destroy_instance(first).unwrap();

        let second = runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_ne!(first, second);
        assert_eq!(
            runtime.check_instance(first),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn only_one_instance_at_a_time() {
        let mut runtime = runtime_without_a_server();
        runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_eq!(
            runtime.create_instance(API_VERSION, &[]),
            Err(xr::Result::ERROR_LIMIT_REACHED)
        );
    }

    #[test]
    fn an_extension_that_is_not_built_is_refused() {
        let mut runtime = runtime_without_a_server();
        let extensions = vec![String::from("XR_KHR_opengl_enable")];

        assert_eq!(
            runtime.create_instance(API_VERSION, &extensions),
            Err(xr::Result::ERROR_EXTENSION_NOT_PRESENT)
        );
    }

    #[test]
    fn a_game_built_for_openxr_1_0_or_1_1_is_accepted() {
        for version in [xr::Version::new(1, 0, 0), xr::Version::new(1, 1, 0)] {
            let mut runtime = runtime_without_a_server();

            assert!(runtime.create_instance(version, &[]).is_ok());
        }
    }

    #[test]
    fn a_game_may_ask_for_the_refresh_rate_extension() {
        let mut runtime = runtime_without_a_server();
        let extensions = vec![String::from(REFRESH_RATE_EXTENSION)];

        assert!(runtime.create_instance(API_VERSION, &extensions).is_ok());
    }

    #[test]
    fn a_game_built_for_a_newer_openxr_is_refused() {
        let mut runtime = runtime_without_a_server();

        assert_eq!(
            runtime.create_instance(xr::Version::new(1, 2, 0), &[]),
            Err(xr::Result::ERROR_API_VERSION_UNSUPPORTED)
        );
        assert_eq!(
            runtime.create_instance(xr::Version::new(2, 0, 0), &[]),
            Err(xr::Result::ERROR_API_VERSION_UNSUPPORTED)
        );
    }

    #[test]
    fn without_the_server_the_hmd_is_unavailable() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_eq!(
            runtime.get_system(instance, HMD),
            Err(xr::Result::ERROR_FORM_FACTOR_UNAVAILABLE)
        );
    }

    #[test]
    fn only_an_hmd_can_be_asked_for() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_eq!(
            runtime.get_system(instance, xr::FormFactor::HANDHELD_DISPLAY),
            Err(xr::Result::ERROR_FORM_FACTOR_UNSUPPORTED)
        );
    }

    #[test]
    fn with_the_server_a_session_opens_and_closes() {
        with_a_server(|runtime| {
            let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
            let system = runtime.get_system(instance, HMD).unwrap();
            assert_eq!(system, HMD_SYSTEM);

            let session = runtime.create_session(instance, system, true).unwrap();

            assert_eq!(runtime.destroy_session(session), Ok(()));
            assert_eq!(
                runtime.destroy_session(session),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn a_session_needs_a_vulkan_device() {
        with_a_server(|runtime| {
            let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
            let system = runtime.get_system(instance, HMD).unwrap();

            assert_eq!(
                runtime.create_session(instance, system, false),
                Err(xr::Result::ERROR_GRAPHICS_DEVICE_INVALID)
            );
        });
    }

    #[test]
    fn a_session_needs_a_valid_system() {
        with_a_server(|runtime| {
            let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
            runtime.get_system(instance, HMD).unwrap();

            assert_eq!(
                runtime.create_session(instance, 77, true),
                Err(xr::Result::ERROR_SYSTEM_INVALID)
            );
        });
    }

    #[test]
    fn only_one_session_at_a_time() {
        with_a_server(|runtime| {
            let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
            let system = runtime.get_system(instance, HMD).unwrap();
            runtime.create_session(instance, system, true).unwrap();

            assert_eq!(
                runtime.create_session(instance, system, true),
                Err(xr::Result::ERROR_LIMIT_REACHED)
            );
        });
    }

    #[test]
    fn a_bad_session_handle_is_an_error() {
        let mut runtime = runtime_without_a_server();
        runtime.create_instance(API_VERSION, &[]).unwrap();

        assert_eq!(
            runtime.destroy_session(NO_SUCH_HANDLE),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn destroying_the_instance_closes_its_session() {
        with_a_server(|runtime| {
            let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
            let system = runtime.get_system(instance, HMD).unwrap();
            let session = runtime.create_session(instance, system, true).unwrap();

            runtime.destroy_instance(instance).unwrap();

            assert_eq!(
                runtime.destroy_session(session),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    const NO_OFFSET: xr::Posef = xr::Posef::IDENTITY;
    const LOCAL: xr::ReferenceSpaceType = xr::ReferenceSpaceType::LOCAL;
    const POSE: xr::ActionType = xr::ActionType::POSE_INPUT;
    const FLOAT: xr::ActionType = xr::ActionType::FLOAT_INPUT;

    fn open_session(runtime: &mut Runtime) -> (u64, u64) {
        let instance = runtime.create_instance(API_VERSION, &vulkan()).unwrap();
        let system = runtime.get_system(instance, HMD).unwrap();
        let session = runtime.create_session(instance, system, true).unwrap();
        (instance, session)
    }

    #[test]
    fn a_reference_space_can_be_created_and_destroyed() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            let space = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            assert_eq!(runtime.destroy_space(space), Ok(()));
            assert_eq!(
                runtime.destroy_space(space),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn every_listed_reference_space_can_be_created() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            for kind in REFERENCE_SPACES {
                assert!(
                    runtime
                        .create_reference_space(session, kind, NO_OFFSET)
                        .is_ok()
                );
            }
        });
    }

    #[test]
    fn a_reference_space_that_is_not_listed_is_refused() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            let unbounded = xr::ReferenceSpaceType::UNBOUNDED_MSFT;
            assert_eq!(
                runtime.create_reference_space(session, unbounded, NO_OFFSET),
                Err(xr::Result::ERROR_REFERENCE_SPACE_UNSUPPORTED)
            );
            assert_eq!(
                runtime.play_area_size(session, unbounded),
                Err(xr::Result::ERROR_REFERENCE_SPACE_UNSUPPORTED)
            );
        });
    }

    #[test]
    fn the_stage_starts_on_the_floor_where_positions_are_measured_from() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let stage = xr::ReferenceSpaceType::STAGE;
            let floor = xr::ReferenceSpaceType::LOCAL_FLOOR;
            let stage = runtime
                .create_reference_space(session, stage, NO_OFFSET)
                .unwrap();
            let floor = runtime
                .create_reference_space(session, floor, NO_OFFSET)
                .unwrap();
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            let stage_in_local = runtime.locate_space(stage, local).unwrap().unwrap();
            let floor_in_local = runtime.locate_space(floor, local).unwrap().unwrap();

            assert_eq!(stage_in_local.position.y, 0.0);
            assert_eq!(floor_in_local.position.y, 0.0);
        });
    }

    #[test]
    fn no_play_area_size_is_known() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            let size = runtime.play_area_size(session, xr::ReferenceSpaceType::STAGE);

            assert_eq!(size, Ok(None));
        });
    }

    #[test]
    fn only_ninety_hertz_or_no_wish_can_be_asked_for() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            assert_eq!(runtime.request_refresh_rate(session, 90.0), Ok(()));
            assert_eq!(runtime.request_refresh_rate(session, 0.0), Ok(()));
            assert_eq!(
                runtime.request_refresh_rate(session, 120.0),
                Err(xr::Result::ERROR_DISPLAY_REFRESH_RATE_UNSUPPORTED_FB)
            );
        });
    }

    #[test]
    fn a_space_needs_a_rotation_of_length_one() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let mut all_zero = NO_OFFSET;
            all_zero.orientation.w = 0.0;
            let mut not_a_number = NO_OFFSET;
            not_a_number.orientation.x = f32::NAN;

            assert_eq!(
                runtime.create_reference_space(session, LOCAL, all_zero),
                Err(xr::Result::ERROR_POSE_INVALID)
            );
            assert_eq!(
                runtime.create_reference_space(session, LOCAL, not_a_number),
                Err(xr::Result::ERROR_POSE_INVALID)
            );
        });
    }

    #[test]
    fn a_space_needs_a_valid_session() {
        with_a_server(|runtime| {
            open_session(runtime);

            assert_eq!(
                runtime.create_reference_space(NO_SUCH_HANDLE, LOCAL, NO_OFFSET),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.check_session(NO_SUCH_HANDLE),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn closing_the_session_destroys_its_spaces() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let space = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            runtime.destroy_session(session).unwrap();

            assert_eq!(
                runtime.destroy_space(space),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn a_path_round_trips_through_the_instance() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();

        let path = runtime.string_to_path(instance, "/user/hand/left").unwrap();

        assert_eq!(
            runtime.path_to_string(instance, path),
            Ok(String::from("/user/hand/left"))
        );
        assert_eq!(
            runtime.string_to_path(NO_SUCH_HANDLE, "/user/hand/left"),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn actions_and_their_sets_can_be_created_and_destroyed() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();

        let set = runtime.create_action_set(instance, "gameplay").unwrap();
        let action = runtime.create_action(set, "grab", FLOAT).unwrap();

        assert_eq!(runtime.destroy_action(action), Ok(()));
        assert_eq!(runtime.destroy_action_set(set), Ok(()));
        assert_eq!(
            runtime.create_action(set, "grab", FLOAT),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn bindings_can_be_suggested_for_any_known_path() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();
        let profile = "/interaction_profiles/khr/simple_controller";
        let profile = runtime.string_to_path(instance, profile).unwrap();

        assert_eq!(runtime.suggest_bindings(instance, profile, &[]), Ok(()));
        assert_eq!(
            runtime.suggest_bindings(instance, profile + 1, &[]),
            Err(xr::Result::ERROR_PATH_INVALID)
        );
    }

    #[test]
    fn an_action_space_needs_a_pose_action() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);
            let set = runtime.create_action_set(instance, "gameplay").unwrap();
            let hand = runtime.create_action(set, "hand_pose", POSE).unwrap();
            let grab = runtime.create_action(set, "grab", FLOAT).unwrap();

            let space = runtime
                .create_action_space(session, hand, 0, NO_OFFSET)
                .unwrap();

            assert_eq!(runtime.destroy_space(space), Ok(()));
            assert_eq!(
                runtime.create_action_space(session, grab, 0, NO_OFFSET),
                Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH)
            );
            assert_eq!(
                runtime.create_action_space(session, NO_SUCH_HANDLE, 0, NO_OFFSET),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn action_sets_are_attached_to_a_session_once() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);
            let set = runtime.create_action_set(instance, "gameplay").unwrap();

            assert_eq!(runtime.attach_action_sets(session, &[set]), Ok(()));
            assert_eq!(
                runtime.attach_action_sets(session, &[set]),
                Err(xr::Result::ERROR_ACTIONSETS_ALREADY_ATTACHED)
            );
        });
    }

    #[test]
    fn only_sets_that_exist_can_be_attached() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            assert_eq!(
                runtime.attach_action_sets(session, &[NO_SUCH_HANDLE]),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.attach_action_sets(session, &[]),
                Err(xr::Result::ERROR_VALIDATION_FAILURE)
            );
        });
    }

    #[test]
    fn actions_cannot_be_read_before_their_sets_are_attached() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);
            let set = runtime.create_action_set(instance, "gameplay").unwrap();
            let grab = runtime.create_action(set, "grab", FLOAT).unwrap();

            assert_eq!(
                runtime.sync_actions(session, START),
                Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED)
            );
            assert_eq!(
                runtime.action_value(session, grab, FLOAT, 0),
                Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED)
            );
        });
    }

    #[test]
    fn an_action_is_read_as_the_kind_it_was_created_with() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);
            let set = runtime.create_action_set(instance, "gameplay").unwrap();
            let grab = runtime.create_action(set, "grab", FLOAT).unwrap();
            runtime.attach_action_sets(session, &[set]).unwrap();

            assert!(runtime.sync_actions(session, START).is_ok());
            assert!(runtime.action_value(session, grab, FLOAT, 0).is_ok());
            assert_eq!(
                runtime.action_value(session, grab, POSE, 0),
                Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH)
            );
            assert_eq!(
                runtime.action_value(session, NO_SUCH_HANDLE, FLOAT, 0),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
    const OPAQUE: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;
    const START: i64 = 5_000_000_000;

    fn polled_states(runtime: &mut Runtime, instance: u64) -> Vec<xr::SessionState> {
        let mut states = Vec::new();
        while let Some(change) = runtime.poll_event(instance).unwrap() {
            states.push(change.state);
        }
        states
    }

    fn begin_session(runtime: &mut Runtime) -> (u64, u64) {
        let (instance, session) = open_session(runtime);
        runtime.begin_session(session, STEREO).unwrap();
        (instance, session)
    }

    #[test]
    fn a_new_session_becomes_ready() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);

            let first = runtime.poll_event(instance).unwrap().unwrap();

            assert_eq!(first.session, session);
            assert_eq!(first.state, xr::SessionState::IDLE);
            assert_eq!(polled_states(runtime, instance), [xr::SessionState::READY]);
            assert_eq!(runtime.poll_event(instance), Ok(None));
        });
    }

    #[test]
    fn events_need_a_valid_instance() {
        let mut runtime = runtime_without_a_server();

        assert_eq!(
            runtime.poll_event(NO_SUCH_HANDLE),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn a_begun_session_becomes_focused() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);
            polled_states(runtime, instance);

            runtime.begin_session(session, STEREO).unwrap();

            assert_eq!(
                polled_states(runtime, instance),
                [
                    xr::SessionState::SYNCHRONIZED,
                    xr::SessionState::VISIBLE,
                    xr::SessionState::FOCUSED
                ]
            );
        });
    }

    #[test]
    fn a_session_begins_only_once_and_only_in_stereo() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            assert_eq!(
                runtime.begin_session(session, xr::ViewConfigurationType::PRIMARY_MONO),
                Err(xr::Result::ERROR_VIEW_CONFIGURATION_TYPE_UNSUPPORTED)
            );
            assert_eq!(runtime.begin_session(session, STEREO), Ok(()));
            assert_eq!(
                runtime.begin_session(session, STEREO),
                Err(xr::Result::ERROR_SESSION_RUNNING)
            );
        });
    }

    #[test]
    fn a_session_leaves_through_stopping_idle_and_exiting() {
        with_a_server(|runtime| {
            let (instance, session) = begin_session(runtime);
            polled_states(runtime, instance);

            runtime.request_exit_session(session).unwrap();
            let after_request = polled_states(runtime, instance);
            runtime.end_session(session).unwrap();
            let after_end = polled_states(runtime, instance);

            assert_eq!(
                after_request,
                [
                    xr::SessionState::VISIBLE,
                    xr::SessionState::SYNCHRONIZED,
                    xr::SessionState::STOPPING
                ]
            );
            assert_eq!(
                after_end,
                [xr::SessionState::IDLE, xr::SessionState::EXITING]
            );
        });
    }

    #[test]
    fn a_server_that_says_stop_moves_the_session_to_stopping() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let running = std::thread::spawn(move || {
            let mut runtime = Runtime::new(socket_path);
            let (instance, session) = begin_session(&mut runtime);
            polled_states(&mut runtime, instance);
            runtime.update_head(session).unwrap();
            let after_the_first = polled_states(&mut runtime, instance);
            runtime.update_head(session).unwrap();
            let after_the_second = polled_states(&mut runtime, instance);
            (after_the_first, after_the_second)
        });
        let mut stop = Tracking::head_only(Some(Pose::IDENTITY));
        stop.game_should_stop = true;
        while !running.is_finished() {
            server.answer_requests(&stop);
            sleep(Duration::from_millis(1));
        }

        let (after_the_first, after_the_second) = running.join().unwrap();
        assert_eq!(
            after_the_first,
            [
                xr::SessionState::VISIBLE,
                xr::SessionState::SYNCHRONIZED,
                xr::SessionState::STOPPING
            ]
        );
        assert!(after_the_second.is_empty());
    }

    #[test]
    fn asking_to_exit_twice_changes_nothing_more() {
        with_a_server(|runtime| {
            let (instance, session) = begin_session(runtime);
            runtime.request_exit_session(session).unwrap();
            polled_states(runtime, instance);

            assert_eq!(runtime.request_exit_session(session), Ok(()));
            assert_eq!(polled_states(runtime, instance), []);
        });
    }

    #[test]
    fn a_session_cannot_end_before_it_is_stopping() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            assert_eq!(
                runtime.end_session(session),
                Err(xr::Result::ERROR_SESSION_NOT_RUNNING)
            );
            assert_eq!(
                runtime.request_exit_session(session),
                Err(xr::Result::ERROR_SESSION_NOT_RUNNING)
            );

            runtime.begin_session(session, STEREO).unwrap();

            assert_eq!(
                runtime.end_session(session),
                Err(xr::Result::ERROR_SESSION_NOT_STOPPING)
            );
        });
    }

    #[test]
    fn an_ended_session_cannot_begin_again() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            runtime.request_exit_session(session).unwrap();
            runtime.end_session(session).unwrap();

            assert_eq!(
                runtime.begin_session(session, STEREO),
                Err(xr::Result::ERROR_SESSION_NOT_READY)
            );
        });
    }

    #[test]
    fn closing_the_session_drops_its_unread_events() {
        with_a_server(|runtime| {
            let (instance, session) = open_session(runtime);

            runtime.destroy_session(session).unwrap();

            assert_eq!(runtime.poll_event(instance), Ok(None));
        });
    }

    #[test]
    fn frames_need_a_running_session() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            assert_eq!(
                runtime.wait_frame(session, START),
                Err(xr::Result::ERROR_SESSION_NOT_RUNNING)
            );
            assert_eq!(
                runtime.begin_frame(session),
                Err(xr::Result::ERROR_SESSION_NOT_RUNNING)
            );
            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[], &[]),
                Err(xr::Result::ERROR_SESSION_NOT_RUNNING)
            );
        });
    }

    #[test]
    fn a_running_session_gives_one_frame_per_period() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);

            let first = runtime.wait_frame(session, START).unwrap();
            assert_eq!(runtime.begin_frame(session), Ok(Begun::Fresh));
            assert_eq!(runtime.end_frame(session, OPAQUE, &[], &[]), Ok(()));
            let second = runtime.wait_frame(session, START + 1).unwrap();

            assert!(first.should_render);
            assert_eq!(first.timing.wake_at_nanos, START);
            assert_eq!(
                second.timing.wake_at_nanos,
                START + crate::frames::FRAME_PERIOD_NANOS
            );
        });
    }

    #[test]
    fn a_stopping_session_is_told_not_to_render() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            runtime.request_exit_session(session).unwrap();

            let frame = runtime.wait_frame(session, START).unwrap();

            assert!(!frame.should_render);
        });
    }

    #[test]
    fn a_frame_must_be_ended_with_the_opaque_blend_mode() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();

            assert_eq!(
                runtime.end_frame(session, xr::EnvironmentBlendMode::ADDITIVE, &[], &[]),
                Err(xr::Result::ERROR_ENVIRONMENT_BLEND_MODE_UNSUPPORTED)
            );
            assert_eq!(runtime.end_frame(session, OPAQUE, &[], &[]), Ok(()));
        });
    }

    const VIEW: xr::ReferenceSpaceType = xr::ReferenceSpaceType::VIEW;
    const HEAD: Pose = Pose {
        position: Position {
            x: 0.5,
            y: 1.6,
            z: -0.25,
        },
        rotation: Rotation {
            x: 0.0,
            y: std::f32::consts::FRAC_1_SQRT_2,
            z: 0.0,
            w: std::f32::consts::FRAC_1_SQRT_2,
        },
    };

    #[test]
    fn the_view_space_is_where_the_server_says_the_head_is() {
        with_the_head_at(Some(HEAD), |runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let view = runtime
                .create_reference_space(session, VIEW, NO_OFFSET)
                .unwrap();

            let located = runtime.locate_space(view, local).unwrap().unwrap();

            assert_close(located, from_common(HEAD));
        });
    }

    #[test]
    fn a_head_that_is_not_tracked_cannot_be_located() {
        with_the_head_at(None, |runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let view = runtime
                .create_reference_space(session, VIEW, NO_OFFSET)
                .unwrap();

            assert_eq!(runtime.update_head(session), Ok(()));
            assert_eq!(runtime.locate_space(view, local), Ok(None));
            assert_eq!(runtime.locate_views(session, STEREO, local), Ok(None));
            assert!(runtime.locate_space(local, local).unwrap().is_some());
        });
    }

    #[test]
    fn locating_needs_spaces_that_exist() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            assert_eq!(
                runtime.locate_space(NO_SUCH_HANDLE, local),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.locate_space(local, NO_SUCH_HANDLE),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.locate_views(session, STEREO, NO_SUCH_HANDLE),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.update_head(NO_SUCH_HANDLE),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn the_eyes_sit_left_and_right_of_the_head() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            let eyes = runtime.locate_views(session, STEREO, local).unwrap();
            let [left, right] = eyes.unwrap();

            assert_close(left, at(-EYE_DISTANCE / 2.0, 0.0, 0.0));
            assert_close(right, at(EYE_DISTANCE / 2.0, 0.0, 0.0));
        });
    }

    #[test]
    fn the_eyes_turn_with_the_head() {
        with_the_head_at(Some(HEAD), |runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            let eyes = runtime.locate_views(session, STEREO, local).unwrap();
            let [left, right] = eyes.unwrap();

            let half = EYE_DISTANCE / 2.0;
            assert_close(left, facing_left_at(0.5, 1.6, -0.25 + half));
            assert_close(right, facing_left_at(0.5, 1.6, -0.25 - half));
        });
    }

    #[test]
    fn seen_from_the_view_space_the_eyes_do_not_move() {
        with_the_head_at(Some(HEAD), |runtime| {
            let (_, session) = open_session(runtime);
            let view = runtime
                .create_reference_space(session, VIEW, NO_OFFSET)
                .unwrap();

            let eyes = runtime.locate_views(session, STEREO, view).unwrap();
            let [left, _] = eyes.unwrap();

            assert_close(left, at(-EYE_DISTANCE / 2.0, 0.0, 0.0));
        });
    }

    #[test]
    fn views_are_located_only_in_stereo() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();

            assert_eq!(
                runtime.locate_views(session, xr::ViewConfigurationType::PRIMARY_MONO, local),
                Err(xr::Result::ERROR_VIEW_CONFIGURATION_TYPE_UNSUPPORTED)
            );
        });
    }

    fn draw_into(runtime: &mut Runtime, swapchain: u64) -> u32 {
        let image = runtime.acquire_image(swapchain).unwrap();
        runtime.wait_for_image(swapchain).unwrap();
        runtime.release_image(swapchain).unwrap();
        image
    }

    #[test]
    fn a_swapchain_can_be_created_drawn_into_and_destroyed() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);

            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();

            assert_eq!(runtime.check_swapchain(swapchain), Ok(()));
            assert_eq!(draw_into(runtime, swapchain), 0);
            assert_eq!(draw_into(runtime, swapchain), 1);
            assert_eq!(runtime.destroy_swapchain(swapchain), Ok(()));
            assert_eq!(
                runtime.acquire_image(swapchain),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.destroy_swapchain(swapchain),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn a_swapchain_needs_a_valid_session_and_request() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let mut odd_format = EYE_SIZED;
            odd_format.format = 126;

            assert_eq!(
                runtime.create_swapchain(NO_SUCH_HANDLE, &EYE_SIZED),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.create_swapchain(session, &odd_format),
                Err(xr::Result::ERROR_SWAPCHAIN_FORMAT_UNSUPPORTED)
            );
        });
    }

    #[test]
    fn closing_the_session_destroys_its_swapchains() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();

            runtime.destroy_session(session).unwrap();

            assert_eq!(
                runtime.check_swapchain(swapchain),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn a_frame_can_end_with_a_picture_for_each_eye() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            let left = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            let right = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();
            draw_into(runtime, left);
            draw_into(runtime, right);
            let views = [whole_image_of(left), whole_image_of(right)];

            assert_eq!(runtime.end_frame(session, OPAQUE, &views, &[]), Ok(()));
        });
    }

    #[test]
    fn a_frame_cannot_end_with_a_picture_that_was_never_drawn() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();

            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[whole_image_of(swapchain)], &[]),
                Err(xr::Result::ERROR_LAYER_INVALID)
            );
            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[whole_image_of(NO_SUCH_HANDLE)], &[]),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(runtime.end_frame(session, OPAQUE, &[], &[]), Ok(()));
        });
    }

    #[test]
    fn a_swapchain_can_be_shared_with_the_server() {
        with_a_server(|runtime| {
            let (_, session) = open_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            let stand_in = std::fs::File::open("/dev/null").unwrap();
            let images = [OwnedFd::from(stand_in)];

            assert_eq!(runtime.share_swapchain(swapchain, 1024, 0, &images), Ok(()));
            assert_eq!(
                runtime.share_swapchain(NO_SUCH_HANDLE, 1024, 0, &images),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }

    #[test]
    fn a_frame_shows_at_most_two_views() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();
            draw_into(runtime, swapchain);
            let views = [whole_image_of(swapchain); 3];

            assert_eq!(
                runtime.end_frame(session, OPAQUE, &views, &[]),
                Err(xr::Result::ERROR_LAYER_LIMIT_EXCEEDED)
            );
        });
    }

    fn sign_in(space: u64, swapchain: u64, z: f32) -> ExtraLayer {
        let mut pose = NO_OFFSET;
        pose.position.z = z;
        ExtraLayer {
            view: whole_image_of(swapchain),
            alpha: LayerAlpha::Straight,
            place: ExtraPlace::Quad {
                space,
                pose,
                width: 1.0,
                height: 0.5,
                seen_by: SeenBy::BothEyes,
            },
        }
    }

    fn where_the_head_sees(layer: &FrameLayer) -> Position {
        let LayerPlace::Quad {
            seen_from_the_head, ..
        } = layer.place
        else {
            panic!("expected a quad");
        };
        seen_from_the_head.position
    }

    #[test]
    fn a_quad_layer_is_sent_as_the_head_sees_it() {
        let mut head = Pose::IDENTITY;
        head.position.x = 1.0;
        with_the_head_at(Some(head), |runtime| {
            let (_, session) = begin_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            let room = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let face = runtime
                .create_reference_space(session, VIEW, NO_OFFSET)
                .unwrap();
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();
            draw_into(runtime, swapchain);
            let extra = [
                sign_in(room, swapchain, -2.0),
                sign_in(face, swapchain, -3.0),
            ];

            let instance = runtime.only_instance().unwrap();
            let frame = instance.frame_for_the_server(&[], &extra).unwrap();

            assert_eq!(frame.layers.len(), 2);
            let in_the_room = where_the_head_sees(&frame.layers[0]);
            let on_the_face = where_the_head_sees(&frame.layers[1]);
            assert_eq!((in_the_room.x, in_the_room.z), (-1.0, -2.0));
            assert_eq!((on_the_face.x, on_the_face.z), (0.0, -3.0));
            assert_eq!(frame.layers[0].alpha, LayerAlpha::Straight);
            assert_eq!(runtime.end_frame(session, OPAQUE, &[], &extra), Ok(()));
        });
    }

    #[test]
    fn a_quad_layer_is_left_out_while_the_head_is_not_tracked() {
        with_the_head_at(None, |runtime| {
            let (_, session) = begin_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            let room = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            draw_into(runtime, swapchain);
            let second_picture = ExtraLayer {
                view: whole_image_of(swapchain),
                alpha: LayerAlpha::Premultiplied,
                place: ExtraPlace::WholeEye(Eye::Left),
            };
            let extra = [sign_in(room, swapchain, -2.0), second_picture];

            let instance = runtime.only_instance().unwrap();
            let frame = instance.frame_for_the_server(&[], &extra).unwrap();

            assert_eq!(frame.layers.len(), 1);
            assert_eq!(frame.layers[0].place, LayerPlace::WholeEye(Eye::Left));
        });
    }

    #[test]
    fn a_bad_extra_layer_is_refused() {
        with_a_server(|runtime| {
            let (_, session) = begin_session(runtime);
            let swapchain = runtime.create_swapchain(session, &EYE_SIZED).unwrap();
            let room = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            runtime.wait_frame(session, START).unwrap();
            runtime.begin_frame(session).unwrap();
            draw_into(runtime, swapchain);
            let good = sign_in(room, swapchain, -2.0);
            let no_space = sign_in(NO_SUCH_HANDLE, swapchain, -2.0);
            let no_swapchain = sign_in(room, NO_SUCH_HANDLE, -2.0);
            let too_many = [good; MOST_EXTRA_LAYERS + 1];

            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[], &[no_space]),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[], &[no_swapchain]),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
            assert_eq!(
                runtime.end_frame(session, OPAQUE, &[], &too_many),
                Err(xr::Result::ERROR_LAYER_LIMIT_EXCEEDED)
            );
            assert_eq!(runtime.end_frame(session, OPAQUE, &[], &[good]), Ok(()));
        });
    }

    const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";
    const BUZZ: xr::ActionType = xr::ActionType::VIBRATION_OUTPUT;
    const RIGHT_HAND: Pose = Pose {
        position: Position {
            x: 0.2,
            y: 1.3,
            z: -0.4,
        },
        rotation: Pose::IDENTITY.rotation,
    };

    struct Game {
        instance: u64,
        session: u64,
        set: u64,
        grab: u64,
        hand_pose: u64,
        buzz: u64,
        right: u64,
        left: u64,
    }

    fn squeezing_right_hand() -> Tracking {
        let mut tracking = Tracking::head_only(Some(Pose::IDENTITY));
        tracking.right.pose = Some(RIGHT_HAND);
        tracking.right.input.grip = 1.0;
        tracking
    }

    fn with_a_squeezing_right_hand(test: fn(&mut Runtime)) {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let running = std::thread::spawn(move || {
            test(&mut Runtime::new(socket_path));
        });
        while !running.is_finished() {
            server.answer_requests(&squeezing_right_hand());
            sleep(Duration::from_millis(1));
        }
        running.join().unwrap();
    }

    fn game_with_touch_bindings(runtime: &mut Runtime) -> Game {
        let (instance, session) = begin_session(runtime);
        let set = runtime.create_action_set(instance, "gameplay").unwrap();
        let grab = runtime.create_action(set, "grab", FLOAT).unwrap();
        let hand_pose = runtime.create_action(set, "hand_pose", POSE).unwrap();
        let buzz = runtime.create_action(set, "buzz", BUZZ).unwrap();
        let mut path = |text: &str| runtime.string_to_path(instance, text).unwrap();
        let suggested = [
            (grab, path("/user/hand/left/input/squeeze/value")),
            (grab, path("/user/hand/right/input/squeeze/value")),
            (hand_pose, path("/user/hand/left/input/grip/pose")),
            (hand_pose, path("/user/hand/right/input/grip/pose")),
            (buzz, path("/user/hand/right/output/haptic")),
            (grab, path("/user/hand/left/input/trackpad/x")),
        ];
        let profile = path(TOUCH);
        let right = path("/user/hand/right");
        let left = path("/user/hand/left");
        runtime
            .suggest_bindings(instance, profile, &suggested)
            .unwrap();
        Game {
            instance,
            session,
            set,
            grab,
            hand_pose,
            buzz,
            right,
            left,
        }
    }

    fn attached_game(runtime: &mut Runtime) -> Game {
        let game = game_with_touch_bindings(runtime);
        runtime
            .attach_action_sets(game.session, &[game.set])
            .unwrap();
        runtime.update_head(game.session).unwrap();
        game
    }

    #[test]
    fn a_squeeze_on_the_controller_reaches_the_action() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);

            let synced = runtime.sync_actions(game.session, START);
            let right = runtime.action_value(game.session, game.grab, FLOAT, game.right);
            let left = runtime.action_value(game.session, game.grab, FLOAT, game.left);
            let either = runtime.action_value(game.session, game.grab, FLOAT, 0);

            assert_eq!(synced, Ok(Synced::Focused));
            let right = right.unwrap();
            assert_eq!(right.x, 1.0);
            assert!(right.active && right.changed);
            assert_eq!(right.last_change_nanos, START);
            assert!(!left.unwrap().active);
            assert_eq!(either.unwrap().x, 1.0);
        });
    }

    #[test]
    fn actions_read_nothing_until_they_are_synced() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);

            let value = runtime.action_value(game.session, game.grab, FLOAT, game.right);

            assert_eq!(value, Ok(Value::default()));
        });
    }

    #[test]
    fn a_session_that_is_not_focused_reads_nothing() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);
            runtime.sync_actions(game.session, START).unwrap();
            runtime.request_exit_session(game.session).unwrap();

            let synced = runtime.sync_actions(game.session, START + 1);
            let value = runtime.action_value(game.session, game.grab, FLOAT, game.right);

            assert_eq!(synced, Ok(Synced::NotFocused));
            assert_eq!(value, Ok(Value::default()));
        });
    }

    #[test]
    fn an_action_can_only_be_asked_about_a_hand() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);
            let head = runtime.string_to_path(game.instance, "/user/head").unwrap();

            assert_eq!(
                runtime.action_value(game.session, game.grab, FLOAT, head),
                Err(xr::Result::ERROR_PATH_UNSUPPORTED)
            );
        });
    }

    #[test]
    fn a_hand_space_is_where_the_controller_is() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);
            let session = game.session;
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let right = runtime
                .create_action_space(session, game.hand_pose, game.right, NO_OFFSET)
                .unwrap();
            let left = runtime
                .create_action_space(session, game.hand_pose, game.left, NO_OFFSET)
                .unwrap();

            let right_located = runtime.locate_space(right, local).unwrap();

            assert_close(right_located.unwrap(), from_common(RIGHT_HAND));
            assert_eq!(runtime.locate_space(left, local), Ok(None));
        });
    }

    #[test]
    fn a_hand_space_cannot_be_located_before_its_sets_are_attached() {
        with_a_squeezing_right_hand(|runtime| {
            let game = game_with_touch_bindings(runtime);
            let session = game.session;
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let right = runtime
                .create_action_space(session, game.hand_pose, game.right, NO_OFFSET)
                .unwrap();
            runtime.update_head(session).unwrap();

            assert_eq!(runtime.locate_space(right, local), Ok(None));
        });
    }

    #[test]
    fn attaching_picks_the_touch_profile_and_says_so_once() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);
            let touch = runtime.string_to_path(game.instance, TOUCH).unwrap();

            let profile = runtime.current_profile(game.session, game.right);
            let first = runtime.poll_profile_change(game.instance);
            let second = runtime.poll_profile_change(game.instance);

            assert_eq!(profile, Ok(touch));
            assert_eq!(first, Ok(Some(game.session)));
            assert_eq!(second, Ok(None));
        });
    }

    #[test]
    fn without_suggestions_there_is_no_profile() {
        with_a_server(|runtime| {
            let (instance, session) = begin_session(runtime);
            let set = runtime.create_action_set(instance, "gameplay").unwrap();
            let right = runtime
                .string_to_path(instance, "/user/hand/right")
                .unwrap();
            runtime.attach_action_sets(session, &[set]).unwrap();

            assert_eq!(runtime.current_profile(session, right), Ok(0));
            assert_eq!(runtime.poll_profile_change(instance), Ok(None));
        });
    }

    #[test]
    fn bindings_can_only_be_suggested_for_actions_that_exist() {
        let mut runtime = runtime_without_a_server();
        let instance = runtime.create_instance(API_VERSION, &[]).unwrap();
        let profile = runtime.string_to_path(instance, TOUCH).unwrap();
        let path = "/user/hand/left/input/squeeze/value";
        let path = runtime.string_to_path(instance, path).unwrap();

        assert_eq!(
            runtime.suggest_bindings(instance, profile, &[(NO_SUCH_HANDLE, path)]),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn the_sources_bound_to_an_action_can_be_listed_and_named() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);

            let sources = runtime.bound_sources(game.session, game.grab).unwrap();
            let mut names = Vec::new();
            for source in &sources {
                names.push(runtime.source_name(game.session, *source).unwrap());
            }

            assert_eq!(names, ["Left Hand squeeze", "Right Hand squeeze"]);
        });
    }

    #[test]
    fn only_a_vibration_action_can_buzz() {
        with_a_squeezing_right_hand(|runtime| {
            let game = attached_game(runtime);
            let session = game.session;

            assert_eq!(runtime.vibrate(session, game.buzz, 0, 1.0, -1), Ok(()));
            assert_eq!(
                runtime.vibrate(session, game.grab, 0, 1.0, -1),
                Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH)
            );
        });
    }

    #[test]
    fn a_buzz_lasts_at_least_a_millisecond_and_fits_the_message() {
        assert_eq!(buzz_millis(-1), 20);
        assert_eq!(buzz_millis(0), 20);
        assert_eq!(buzz_millis(1), 1);
        assert_eq!(buzz_millis(300_000_000), 300);
        assert_eq!(buzz_millis(i64::MAX), u16::MAX);
    }

    const WAIST: &str = "/user/vive_tracker_htcx/role/waist";
    const LEFT_FOOT: &str = "/user/vive_tracker_htcx/role/left_foot";
    const CHEST: &str = "/user/vive_tracker_htcx/role/chest";

    fn waist_pose() -> Pose {
        let mut waist = Pose::IDENTITY;
        waist.position.y = 0.95;
        waist
    }

    fn with_a_waist_tracker(test: fn(&mut Runtime)) {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let running = std::thread::spawn(move || {
            test(&mut Runtime::new(socket_path));
        });
        let mut tracking = Tracking::head_only(Some(Pose::IDENTITY));
        tracking
            .trackers
            .set(TrackerRole::Waist, Some(waist_pose()));
        while !running.is_finished() {
            server.answer_requests(&tracking);
            sleep(Duration::from_millis(1));
        }
        running.join().unwrap();
    }

    struct BodyGame {
        instance: u64,
        session: u64,
        body_pose: u64,
    }

    fn game_with_tracker_bindings(runtime: &mut Runtime) -> BodyGame {
        let (instance, session) = begin_session(runtime);
        let set = runtime.create_action_set(instance, "body").unwrap();
        let body_pose = runtime.create_action(set, "body_pose", POSE).unwrap();
        let mut path = |text: &str| runtime.string_to_path(instance, text).unwrap();
        let suggested = [
            (body_pose, path(&format!("{WAIST}/input/grip/pose"))),
            (body_pose, path(&format!("{LEFT_FOOT}/input/grip/pose"))),
            (body_pose, path(&format!("{CHEST}/input/grip/pose"))),
        ];
        let profile = path(TRACKER_PROFILE);
        runtime
            .suggest_bindings(instance, profile, &suggested)
            .unwrap();
        runtime.attach_action_sets(session, &[set]).unwrap();
        runtime.update_head(session).unwrap();
        BodyGame {
            instance,
            session,
            body_pose,
        }
    }

    #[test]
    fn a_game_may_ask_for_the_tracker_extension() {
        let mut runtime = runtime_without_a_server();
        let mut extensions = vulkan();
        extensions.push(String::from(TRACKER_EXTENSION));

        assert!(runtime.create_instance(API_VERSION, &extensions).is_ok());
    }

    #[test]
    fn a_tracker_space_is_where_the_tracker_is() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            let session = game.session;
            let waist_path = runtime.string_to_path(game.instance, WAIST).unwrap();
            let foot_path = runtime.string_to_path(game.instance, LEFT_FOOT).unwrap();
            let chest_path = runtime.string_to_path(game.instance, CHEST).unwrap();
            let local = runtime
                .create_reference_space(session, LOCAL, NO_OFFSET)
                .unwrap();
            let mut space_under = |path: u64| {
                runtime
                    .create_action_space(session, game.body_pose, path, NO_OFFSET)
                    .unwrap()
            };
            let waist = space_under(waist_path);
            let foot = space_under(foot_path);
            let chest = space_under(chest_path);

            let waist_located = runtime.locate_space(waist, local).unwrap();

            assert_close(waist_located.unwrap(), from_common(waist_pose()));
            assert_eq!(runtime.locate_space(foot, local), Ok(None));
            assert_eq!(runtime.locate_space(chest, local), Ok(None));
        });
    }

    #[test]
    fn only_a_tracker_that_is_there_has_the_tracker_profile() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            let mut path = |text: &str| runtime.string_to_path(game.instance, text).unwrap();
            let (waist, foot, chest) = (path(WAIST), path(LEFT_FOOT), path(CHEST));
            let tracker_profile = path(TRACKER_PROFILE);

            assert_eq!(
                runtime.current_profile(game.session, waist),
                Ok(tracker_profile)
            );
            assert_eq!(runtime.current_profile(game.session, foot), Ok(0));
            assert_eq!(runtime.current_profile(game.session, chest), Ok(0));
        });
    }

    #[test]
    fn the_pose_action_is_active_only_for_a_tracker_that_is_there() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            let waist = runtime.string_to_path(game.instance, WAIST).unwrap();
            let foot = runtime.string_to_path(game.instance, LEFT_FOOT).unwrap();

            let at_the_waist = runtime.action_value(game.session, game.body_pose, POSE, waist);
            let at_the_foot = runtime.action_value(game.session, game.body_pose, POSE, foot);

            assert!(at_the_waist.unwrap().active);
            assert!(!at_the_foot.unwrap().active);
        });
    }

    #[test]
    fn the_trackers_that_are_there_are_listed_with_both_paths() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            let waist = runtime.string_to_path(game.instance, WAIST).unwrap();

            let listed = runtime.tracker_paths(game.instance).unwrap();

            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].1, waist);
            assert_eq!(
                runtime.path_to_string(game.instance, listed[0].0).unwrap(),
                "/user/vive_tracker_htcx/serial/yumevr_waist"
            );
        });
    }

    #[test]
    fn a_tracker_that_appears_is_a_profile_change() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            assert_eq!(runtime.poll_profile_change(game.instance), Ok(None));

            runtime.sync_actions(game.session, START).unwrap();

            assert_eq!(
                runtime.poll_profile_change(game.instance),
                Ok(Some(game.session))
            );
            runtime.sync_actions(game.session, START).unwrap();
            assert_eq!(runtime.poll_profile_change(game.instance), Ok(None));
        });
    }

    #[test]
    fn a_game_with_only_tracker_bindings_has_no_hand_profile() {
        with_a_waist_tracker(|runtime| {
            let game = game_with_tracker_bindings(runtime);
            let right = runtime
                .string_to_path(game.instance, "/user/hand/right")
                .unwrap();

            assert_eq!(runtime.current_profile(game.session, right), Ok(0));
        });
    }
}
