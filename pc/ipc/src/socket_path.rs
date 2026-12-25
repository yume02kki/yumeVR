use std::path::PathBuf;

const SOCKET_NAME: &str = "yumevr.sock";

pub fn default_socket_path() -> PathBuf {
    let folder = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(folder) => PathBuf::from(folder),
        None => std::env::temp_dir(),
    };
    folder.join(SOCKET_NAME)
}
