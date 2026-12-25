use crate::wire::{HEAD_POSE_REQUEST, head_pose_answer};
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use yume_common::Pose;

const REQUEST_BUFFER_SIZE: usize = 64;

pub struct IpcServer {
    listener: UnixListener,
    socket_path: PathBuf,
    clients: Vec<UnixStream>,
}

impl IpcServer {
    pub fn listen(socket_path: &Path) -> io::Result<IpcServer> {
        if UnixStream::connect(socket_path).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        if socket_path.exists() {
            std::fs::remove_file(socket_path)?;
        }
        let listener = UnixListener::bind(socket_path)?;
        listener.set_nonblocking(true)?;
        Ok(IpcServer {
            listener,
            socket_path: socket_path.to_path_buf(),
            clients: Vec::new(),
        })
    }

    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    pub fn answer_requests(&mut self, head: Option<Pose>) {
        self.accept_new_clients();
        let mut still_here = Vec::new();
        for mut client in self.clients.drain(..) {
            if answer_one_client(&mut client, head) {
                still_here.push(client);
            }
        }
        self.clients = still_here;
    }

    fn accept_new_clients(&mut self) {
        while let Ok((client, _address)) = self.listener.accept() {
            if client.set_nonblocking(true).is_ok() {
                self.clients.push(client);
            }
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn answer_one_client(client: &mut UnixStream, head: Option<Pose>) -> bool {
    let mut requests = [0; REQUEST_BUFFER_SIZE];
    let count = match client.read(&mut requests) {
        Ok(0) => return false,
        Ok(count) => count,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => return true,
        Err(_) => return false,
    };
    for request in &requests[..count] {
        if *request != HEAD_POSE_REQUEST {
            return false;
        }
        if client.write_all(&head_pose_answer(head)).is_err() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IpcClient, IpcError};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use yume_common::Pose;

    const SHORT_WAIT: Duration = Duration::from_millis(200);

    static NEXT_SOCKET_NUMBER: AtomicUsize = AtomicUsize::new(0);

    fn unused_socket_path() -> PathBuf {
        let number = NEXT_SOCKET_NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("yume-ipc-test-{}-{number}.sock", std::process::id());
        std::env::temp_dir().join(name)
    }

    fn head_at_x(x: f32) -> Option<Pose> {
        let mut head = Pose::IDENTITY;
        head.position.x = x;
        Some(head)
    }

    fn answer_for_a_while(server: &mut IpcServer, head: Option<Pose>) {
        for _ in 0..50 {
            server.answer_requests(head);
            sleep(Duration::from_millis(1));
        }
    }

    fn ask_while_server_answers(server: &mut IpcServer, head: Option<Pose>) -> Option<Pose> {
        let socket_path = server.socket_path.clone();
        let asking = std::thread::spawn(move || {
            let mut client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
            client.head_pose().unwrap()
        });
        answer_for_a_while(server, head);
        asking.join().unwrap()
    }

    #[test]
    fn a_client_gets_the_head_pose_the_server_has() {
        let mut server = IpcServer::listen(&unused_socket_path()).unwrap();

        assert_eq!(
            ask_while_server_answers(&mut server, head_at_x(0.5)),
            head_at_x(0.5)
        );
    }

    #[test]
    fn a_head_that_is_not_tracked_comes_through_as_none() {
        let mut server = IpcServer::listen(&unused_socket_path()).unwrap();

        assert_eq!(ask_while_server_answers(&mut server, None), None);
    }

    #[test]
    fn one_client_can_ask_many_times() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let asking = std::thread::spawn(move || {
            let mut client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
            let mut answers = Vec::new();
            for _ in 0..5 {
                answers.push(client.head_pose().unwrap());
            }
            answers
        });

        answer_for_a_while(&mut server, head_at_x(0.25));

        assert_eq!(asking.join().unwrap(), vec![head_at_x(0.25); 5]);
    }

    #[test]
    fn connecting_without_a_server_fails_at_once() {
        let result = IpcClient::connect(&unused_socket_path(), SHORT_WAIT);

        assert!(matches!(result, Err(IpcError::ServerGone)));
    }

    #[test]
    fn a_client_notices_when_the_server_dies() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let mut client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        server.answer_requests(None);

        drop(server);

        assert!(matches!(client.head_pose(), Err(IpcError::ServerGone)));
    }

    #[test]
    fn a_client_does_not_hang_when_the_server_never_answers() {
        let socket_path = unused_socket_path();
        let _server = IpcServer::listen(&socket_path).unwrap();
        let mut client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        let started = Instant::now();

        let result = client.head_pose();

        assert!(matches!(result, Err(IpcError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn the_server_notices_when_a_client_dies() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        server.answer_requests(None);
        assert_eq!(server.client_count(), 1);

        drop(client);
        server.answer_requests(None);

        assert_eq!(server.client_count(), 0);
    }

    #[test]
    fn a_client_that_sends_rubbish_is_dropped() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let mut rubbish_sender = UnixStream::connect(&socket_path).unwrap();
        rubbish_sender.write_all(&[99]).unwrap();

        server.answer_requests(None);

        assert_eq!(server.client_count(), 0);
    }

    #[test]
    fn a_second_server_on_the_same_socket_is_refused() {
        let socket_path = unused_socket_path();
        let _first = IpcServer::listen(&socket_path).unwrap();

        let second = IpcServer::listen(&socket_path);

        assert_eq!(second.err().unwrap().kind(), io::ErrorKind::AddrInUse);
    }

    #[test]
    fn a_socket_file_left_by_a_dead_server_is_replaced() {
        let socket_path = unused_socket_path();
        drop(UnixListener::bind(&socket_path).unwrap());
        assert!(socket_path.exists());

        assert!(IpcServer::listen(&socket_path).is_ok());
    }

    #[test]
    fn the_socket_file_is_removed_when_the_server_stops() {
        let socket_path = unused_socket_path();
        let server = IpcServer::listen(&socket_path).unwrap();
        assert!(socket_path.exists());

        drop(server);

        assert!(!socket_path.exists());
    }
}
