use crate::game::{FrameLayer, GameEvent, MOST_EXTRA_LAYERS, MOST_IMAGES_IN_A_SWAPCHAIN, Tracking};
use crate::wire::{REQUEST_SIZE, Request, read_request, tracking_answer};
use rustix::io::Errno;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use std::collections::VecDeque;
use std::io::{self, IoSliceMut, Write};
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const RECEIVE_BUFFER_SIZE: usize = 1024;

pub struct IpcServer {
    listener: UnixListener,
    socket_path: PathBuf,
    clients: Vec<Client>,
    next_game: u64,
}

struct Client {
    game: u64,
    stream: UnixStream,
    unread: Vec<u8>,
    images: VecDeque<OwnedFd>,
    layers: Vec<FrameLayer>,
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
            next_game: 1,
        })
    }

    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    pub fn answer_requests(&mut self, tracking: &Tracking) -> Vec<GameEvent> {
        self.accept_new_clients();
        let mut events = Vec::new();
        let mut still_here = Vec::new();
        for mut client in self.clients.drain(..) {
            if client.answer(tracking, &mut events) {
                still_here.push(client);
            } else {
                events.push(GameEvent::GameLeft { game: client.game });
            }
        }
        self.clients = still_here;
        events
    }

    fn accept_new_clients(&mut self) {
        while let Ok((stream, _address)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_ok() {
                self.clients.push(Client {
                    game: self.next_game,
                    stream,
                    unread: Vec::new(),
                    images: VecDeque::new(),
                    layers: Vec::new(),
                });
                self.next_game += 1;
            }
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

impl Client {
    fn answer(&mut self, tracking: &Tracking, events: &mut Vec<GameEvent>) -> bool {
        let still_connected = self.receive_everything();
        while self.unread.len() >= REQUEST_SIZE {
            let mut bytes = [0; REQUEST_SIZE];
            bytes.copy_from_slice(&self.unread[..REQUEST_SIZE]);
            self.unread.drain(..REQUEST_SIZE);
            let Some(request) = read_request(&bytes) else {
                return false;
            };
            if !self.handle(request, tracking, events) {
                return false;
            }
        }
        still_connected
    }

    fn receive_everything(&mut self) -> bool {
        loop {
            let mut bytes = [0; RECEIVE_BUFFER_SIZE];
            let mut space =
                [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_IMAGES_IN_A_SWAPCHAIN))];
            let mut attached = RecvAncillaryBuffer::new(&mut space);
            let mut data = [IoSliceMut::new(&mut bytes)];
            let flags = RecvFlags::CMSG_CLOEXEC;
            let count = match recvmsg(&self.stream, &mut data, &mut attached, flags) {
                Ok(received) => received.bytes,
                Err(Errno::AGAIN) => return true,
                Err(_) => return false,
            };
            if count == 0 {
                return false;
            }
            for message in attached.drain() {
                if let RecvAncillaryMessage::ScmRights(images) = message {
                    self.images.extend(images);
                }
            }
            self.unread.extend_from_slice(&bytes[..count]);
        }
    }

    fn handle(
        &mut self,
        request: Request,
        tracking: &Tracking,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let game = self.game;
        match request {
            Request::Tracking => {
                return self.stream.write_all(&tracking_answer(tracking)).is_ok();
            }
            Request::Vibration(buzz) => {
                events.push(GameEvent::Vibration { game, buzz });
            }
            Request::SwapchainCreated { info, image_count } => {
                if self.images.len() < image_count {
                    return false;
                }
                let images = self.images.drain(..image_count).collect();
                events.push(GameEvent::SwapchainCreated { game, info, images });
            }
            Request::SwapchainDestroyed { handle } => {
                events.push(GameEvent::SwapchainDestroyed { game, handle });
            }
            Request::LayerAdded(layer) => {
                if self.layers.len() == MOST_EXTRA_LAYERS {
                    return false;
                }
                self.layers.push(layer);
            }
            Request::FrameEnded(mut frame) => {
                frame.layers = std::mem::take(&mut self.layers);
                events.push(GameEvent::FrameEnded { game, frame });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Buzz, FrameView, GameFrame, Hand, IpcClient, IpcError, LayerAlpha, LayerPlace, SeenBy,
        Side, SwapchainInfo,
    };
    use std::fs::File;
    use std::io::{Read, Seek};
    use std::os::fd::AsFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use yume_common::ControllerState;
    use yume_common::Eye;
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
            server.answer_requests(&Tracking::head_only(head));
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
        server.answer_requests(&Tracking::NOTHING);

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
        server.answer_requests(&Tracking::NOTHING);
        assert_eq!(server.client_count(), 1);

        drop(client);
        server.answer_requests(&Tracking::NOTHING);

        assert_eq!(server.client_count(), 0);
    }

    #[test]
    fn a_client_that_sends_rubbish_is_dropped() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let mut rubbish_sender = UnixStream::connect(&socket_path).unwrap();
        rubbish_sender.write_all(&[99; REQUEST_SIZE]).unwrap();

        server.answer_requests(&Tracking::NOTHING);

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

    const INFO: SwapchainInfo = SwapchainInfo {
        handle: 7,
        width: 1832,
        height: 1920,
        layers: 1,
        vulkan_format: 43,
        memory_size: 14_069_760,
        memory_type: 3,
    };

    fn file_containing(text: &str) -> File {
        let number = NEXT_SOCKET_NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("yume-ipc-test-{}-{number}.txt", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file
    }

    fn text_in(image: OwnedFd) -> String {
        let mut file = File::from(image);
        file.rewind().unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        text
    }

    fn connected_pair() -> (IpcServer, IpcClient) {
        let socket_path = unused_socket_path();
        let server = IpcServer::listen(&socket_path).unwrap();
        let client = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        (server, client)
    }

    #[test]
    fn a_swapchain_arrives_with_its_images() {
        let (mut server, mut client) = connected_pair();
        let files = [file_containing("first"), file_containing("second")];
        let images = [files[0].as_fd(), files[1].as_fd()];

        client.share_swapchain(INFO, &images).unwrap();
        let mut events = server.answer_requests(&Tracking::NOTHING);

        assert_eq!(events.len(), 1);
        let Some(GameEvent::SwapchainCreated { game, info, images }) = events.pop() else {
            panic!("expected a swapchain");
        };
        assert_eq!(game, 1);
        assert_eq!(info, INFO);
        let mut texts = Vec::new();
        for image in images {
            texts.push(text_in(image));
        }
        assert_eq!(texts, ["first", "second"]);
    }

    #[test]
    fn two_swapchains_sent_in_a_row_keep_their_own_images() {
        let (mut server, mut client) = connected_pair();
        let files = [file_containing("left"), file_containing("right")];
        let mut other = INFO;
        other.handle = 8;

        client.share_swapchain(INFO, &[files[0].as_fd()]).unwrap();
        client.share_swapchain(other, &[files[1].as_fd()]).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        let mut seen = Vec::new();
        for event in events {
            let GameEvent::SwapchainCreated {
                info, mut images, ..
            } = event
            else {
                panic!("expected a swapchain");
            };
            seen.push((info.handle, text_in(images.remove(0))));
        }
        assert_eq!(
            seen,
            [(7, String::from("left")), (8, String::from("right"))]
        );
    }

    #[test]
    fn a_swapchain_without_its_images_drops_the_client() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let mut liar = UnixStream::connect(&socket_path).unwrap();
        let request = Request::SwapchainCreated {
            info: INFO,
            image_count: 2,
        };
        let bytes = crate::wire::write_request(&request).unwrap();
        liar.write_all(&bytes).unwrap();

        let events = server.answer_requests(&Tracking::NOTHING);

        assert_eq!(server.client_count(), 0);
        assert!(matches!(events[..], [GameEvent::GameLeft { game: 1 }]));
    }

    #[test]
    fn frames_and_destroyed_swapchains_arrive_in_order() {
        let (mut server, mut client) = connected_pair();
        let view = FrameView {
            swapchain: 7,
            image: 1,
            layer: 0,
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        };
        let sign = FrameLayer {
            view,
            alpha: LayerAlpha::Straight,
            place: LayerPlace::Quad {
                seen_from_the_head: Pose::IDENTITY,
                width: 1.0,
                height: 0.5,
                seen_by: SeenBy::BothEyes,
            },
        };
        let second_picture = FrameLayer {
            view,
            alpha: LayerAlpha::Premultiplied,
            place: LayerPlace::WholeEye(Eye::Right),
        };
        let frame = GameFrame {
            head: head_at_x(0.5),
            views: vec![view],
            layers: vec![sign, second_picture],
        };

        client.end_frame(frame.clone()).unwrap();
        client.forget_swapchain(7).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        assert_eq!(events.len(), 2);
        let GameEvent::FrameEnded {
            game,
            frame: arrived,
        } = &events[0]
        else {
            panic!("expected a frame");
        };
        assert_eq!(*game, 1);
        assert_eq!(*arrived, frame);
        assert!(matches!(
            events[1],
            GameEvent::SwapchainDestroyed { game: 1, handle: 7 }
        ));
    }

    #[test]
    fn the_layers_of_one_frame_do_not_stay_for_the_next() {
        let (mut server, mut client) = connected_pair();
        let view = FrameView {
            swapchain: 7,
            image: 0,
            layer: 0,
            x: 0,
            y: 0,
            width: 64,
            height: 64,
        };
        let layer = FrameLayer {
            view,
            alpha: LayerAlpha::Opaque,
            place: LayerPlace::WholeEye(Eye::Left),
        };
        let mut frame = GameFrame {
            head: None,
            views: vec![view],
            layers: vec![layer],
        };

        client.end_frame(frame.clone()).unwrap();
        frame.layers.clear();
        client.end_frame(frame).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        let mut layer_counts = Vec::new();
        for event in &events {
            if let GameEvent::FrameEnded { frame, .. } = event {
                layer_counts.push(frame.layers.len());
            }
        }
        assert_eq!(layer_counts, [1, 0]);
    }

    #[test]
    fn a_client_that_sends_too_many_layers_is_dropped() {
        let (mut server, mut client) = connected_pair();
        let layer = FrameLayer {
            view: FrameView {
                swapchain: 7,
                image: 0,
                layer: 0,
                x: 0,
                y: 0,
                width: 64,
                height: 64,
            },
            alpha: LayerAlpha::Opaque,
            place: LayerPlace::WholeEye(Eye::Left),
        };
        let frame = GameFrame {
            head: None,
            views: Vec::new(),
            layers: vec![layer; MOST_EXTRA_LAYERS + 1],
        };

        client.end_frame(frame).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        assert!(matches!(events[..], [GameEvent::GameLeft { game: 1 }]));
    }

    #[test]
    fn a_request_that_arrives_in_pieces_is_put_together() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let mut slow_sender = UnixStream::connect(&socket_path).unwrap();
        let request = Request::SwapchainDestroyed { handle: 7 };
        let bytes = crate::wire::write_request(&request).unwrap();

        slow_sender.write_all(&bytes[..50]).unwrap();
        let after_the_first_piece = server.answer_requests(&Tracking::NOTHING);
        slow_sender.write_all(&bytes[50..]).unwrap();
        let after_the_rest = server.answer_requests(&Tracking::NOTHING);

        assert!(after_the_first_piece.is_empty());
        assert!(matches!(
            after_the_rest[..],
            [GameEvent::SwapchainDestroyed { game: 1, handle: 7 }]
        ));
    }

    #[test]
    fn each_game_gets_its_own_number_and_leaving_is_reported() {
        let socket_path = unused_socket_path();
        let mut server = IpcServer::listen(&socket_path).unwrap();
        let first = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        let mut second = IpcClient::connect(&socket_path, SHORT_WAIT).unwrap();
        server.answer_requests(&Tracking::NOTHING);

        drop(first);
        second.forget_swapchain(3).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], GameEvent::GameLeft { game: 1 }));
        assert!(matches!(
            events[1],
            GameEvent::SwapchainDestroyed { game: 2, handle: 3 }
        ));
    }

    #[test]
    fn a_client_gets_the_hands_the_server_has() {
        let (mut server, mut client) = connected_pair();
        let mut squeezing = ControllerState::RELEASED;
        squeezing.grip = 1.0;
        let tracking = Tracking {
            game_should_stop: false,
            eye_distance: 0.063,
            head: head_at_x(0.5),
            left: Hand::MISSING,
            right: Hand {
                pose: head_at_x(0.75),
                input: squeezing,
            },
            trackers: yume_common::TrackerPoses::NONE,
        };
        let asking = std::thread::spawn(move || client.tracking().unwrap());

        for _ in 0..50 {
            server.answer_requests(&tracking);
            sleep(Duration::from_millis(1));
        }

        assert_eq!(asking.join().unwrap(), tracking);
    }

    #[test]
    fn a_vibration_reaches_the_server() {
        let (mut server, mut client) = connected_pair();
        let buzz = Buzz {
            side: Side::Left,
            strength: 0.75,
            length_millis: 40,
        };

        client.vibrate(buzz).unwrap();
        let events = server.answer_requests(&Tracking::NOTHING);

        let [
            GameEvent::Vibration {
                game: 1,
                buzz: arrived,
            },
        ] = &events[..]
        else {
            panic!("expected one vibration");
        };
        assert_eq!(*arrived, buzz);
    }
}
