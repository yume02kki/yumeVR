use std::thread::sleep;
use std::time::Duration;
use yume_ipc::{DEFAULT_ANSWER_WAIT, IpcClient, default_socket_path};

fn main() {
    let socket_path = default_socket_path();
    let mut client = match IpcClient::connect(&socket_path, DEFAULT_ANSWER_WAIT) {
        Ok(client) => client,
        Err(error) => {
            println!(
                "could not reach yume-server at {}: {error:?}",
                socket_path.display()
            );
            return;
        }
    };
    loop {
        match client.head_pose() {
            Ok(Some(head)) => {
                let position = head.position;
                println!(
                    "head: x {:.2} y {:.2} z {:.2}",
                    position.x, position.y, position.z
                );
            }
            Ok(None) => println!("head: not tracked"),
            Err(error) => {
                println!("yume-server stopped answering: {error:?}");
                return;
            }
        }
        sleep(Duration::from_millis(250));
    }
}
