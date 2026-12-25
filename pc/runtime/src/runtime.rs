use crate::log::log;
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

pub struct Runtime {
    socket_path: PathBuf,
    next_handle: u64,
    instance: Option<Instance>,
}

struct Instance {
    handle: u64,
    server: Option<IpcClient>,
    session: Option<u64>,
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
        existing.session = Some(handle);
        Ok(handle)
    }

    pub fn destroy_session(&mut self, session: u64) -> Result<(), xr::Result> {
        let Some(existing) = &mut self.instance else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        if existing.session != Some(session) {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        }
        existing.session = None;
        log("session closed");
        Ok(())
    }

    fn new_handle(&mut self) -> u64 {
        let handle = self.next_handle;
        self.next_handle += 1;
        handle
    }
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
}
