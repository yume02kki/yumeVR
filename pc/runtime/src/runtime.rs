use crate::actions::Actions;
use crate::log::log;
use crate::paths::Paths;
use openxr_sys as xr;
use std::path::PathBuf;
use yume_ipc::{DEFAULT_ANSWER_WAIT, IpcClient};

pub const RUNTIME_NAME: &str = "yumeVR";
pub const RUNTIME_VERSION: xr::Version = xr::Version::new(0, 1, 0);
pub const API_VERSION: xr::Version = xr::Version::new(1, 0, 34);
pub const VULKAN_EXTENSION: &str = "XR_KHR_vulkan_enable";
pub const HMD_SYSTEM: u64 = 1;
pub const EYE_COUNT: usize = 2;
pub const EYE_WIDTH: u32 = 1832;
pub const EYE_HEIGHT: u32 = 1920;
pub const SYSTEM_NAME: &str = "yumeVR HMD";
pub const MAX_SWAPCHAIN_WIDTH: u32 = EYE_WIDTH * 2;
pub const MAX_SWAPCHAIN_HEIGHT: u32 = EYE_HEIGHT;
pub const MAX_LAYERS: u32 = 16;
pub const REFERENCE_SPACES: [xr::ReferenceSpaceType; 2] =
    [xr::ReferenceSpaceType::VIEW, xr::ReferenceSpaceType::LOCAL];

const ROTATION_LENGTH_TOLERANCE: f32 = 0.01;

pub struct Runtime {
    socket_path: PathBuf,
    next_handle: u64,
    instance: Option<Instance>,
}

struct Instance {
    handle: u64,
    server: Option<IpcClient>,
    session: Option<Session>,
    paths: Paths,
    actions: Actions,
}

struct Session {
    handle: u64,
    spaces: Vec<u64>,
    action_sets_attached: bool,
}

impl Instance {
    fn session(&mut self, session: u64) -> Result<&mut Session, xr::Result> {
        match &mut self.session {
            Some(existing) if existing.handle == session => Ok(existing),
            _ => Err(xr::Result::ERROR_HANDLE_INVALID),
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
            if extension != VULKAN_EXTENSION {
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
            session: None,
            paths: Paths::default(),
            actions: Actions::default(),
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
        match server.head_pose() {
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
            action_sets_attached: false,
        });
        Ok(handle)
    }

    pub fn destroy_session(&mut self, session: u64) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        instance.session(session)?;
        instance.session = None;
        log("session closed");
        Ok(())
    }

    pub fn check_session(&mut self, session: u64) -> Result<(), xr::Result> {
        self.only_instance()?.session(session)?;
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
        session.spaces.push(handle);
        Ok(handle)
    }

    pub fn create_action_space(
        &mut self,
        session: u64,
        action: u64,
        offset: xr::Posef,
    ) -> Result<u64, xr::Result> {
        let handle = self.new_handle();
        let instance = self.only_instance()?;
        instance.session(session)?;
        if instance.actions.kind_of(action)? != xr::ActionType::POSE_INPUT {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        check_rotation(offset)?;
        instance.session(session)?.spaces.push(handle);
        Ok(handle)
    }

    pub fn destroy_space(&mut self, space: u64) -> Result<(), xr::Result> {
        let Some(session) = &mut self.only_instance()?.session else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        let Some(index) = session.spaces.iter().position(|known| *known == space) else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        session.spaces.remove(index);
        Ok(())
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

    pub fn suggest_bindings(&mut self, instance: u64, profile: u64) -> Result<(), xr::Result> {
        self.checked_instance(instance)?.paths.text_of(profile)?;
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
        instance.session(session)?.action_sets_attached = true;
        Ok(())
    }

    pub fn sync_actions(&mut self, session: u64) -> Result<(), xr::Result> {
        if !self.only_instance()?.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        Ok(())
    }

    pub fn check_action_state(
        &mut self,
        session: u64,
        action: u64,
        wanted: xr::ActionType,
    ) -> Result<(), xr::Result> {
        let instance = self.only_instance()?;
        if !instance.session(session)?.action_sets_attached {
            return Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED);
        }
        if instance.actions.kind_of(action)? != wanted {
            return Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH);
        }
        Ok(())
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::sleep;
    use std::time::Duration;
    use yume_common::Pose;
    use yume_ipc::IpcServer;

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
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let running = std::thread::spawn(move || {
            test(&mut Runtime::new(socket_path));
        });
        while !running.is_finished() {
            server.answer_requests(Some(Pose::IDENTITY));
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
    fn a_game_built_for_a_newer_openxr_is_refused() {
        let mut runtime = runtime_without_a_server();

        assert_eq!(
            runtime.create_instance(xr::Version::new(1, 1, 0), &[]),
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

            assert_eq!(
                runtime.create_reference_space(session, xr::ReferenceSpaceType::STAGE, NO_OFFSET),
                Err(xr::Result::ERROR_REFERENCE_SPACE_UNSUPPORTED)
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

        assert_eq!(runtime.suggest_bindings(instance, profile), Ok(()));
        assert_eq!(
            runtime.suggest_bindings(instance, profile + 1),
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
                .create_action_space(session, hand, NO_OFFSET)
                .unwrap();

            assert_eq!(runtime.destroy_space(space), Ok(()));
            assert_eq!(
                runtime.create_action_space(session, grab, NO_OFFSET),
                Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH)
            );
            assert_eq!(
                runtime.create_action_space(session, NO_SUCH_HANDLE, NO_OFFSET),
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
                runtime.sync_actions(session),
                Err(xr::Result::ERROR_ACTIONSET_NOT_ATTACHED)
            );
            assert_eq!(
                runtime.check_action_state(session, grab, FLOAT),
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

            assert_eq!(runtime.sync_actions(session), Ok(()));
            assert_eq!(runtime.check_action_state(session, grab, FLOAT), Ok(()));
            assert_eq!(
                runtime.check_action_state(session, grab, POSE),
                Err(xr::Result::ERROR_ACTION_TYPE_MISMATCH)
            );
            assert_eq!(
                runtime.check_action_state(session, NO_SUCH_HANDLE, FLOAT),
                Err(xr::Result::ERROR_HANDLE_INVALID)
            );
        });
    }
}
