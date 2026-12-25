use crate::server::{Server, ServerError};
use crate::sound_devices::SoundDevices;
use crate::status::Status;
use crate::test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use crate::video_stream::{CARD_SETTINGS, HMD_PICTURE_HEIGHT, HMD_PICTURE_WIDTH};
use std::time::Instant;
use yume_common::PcTime;
use yume_compositor::Compositor;
use yume_ipc::{IpcServer, default_socket_path};
use yume_net::{Connection, UdpLink};
use yume_protocol::DeviceStatus;
use yume_video::{CardEncoder, CardPicture, VideoError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub port: u16,
    pub software: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub status: Status,
    pub devices: Option<DeviceStatus>,
    pub left_hand_tracked: bool,
    pub right_hand_tracked: bool,
    pub games: usize,
    pub showing_a_game: bool,
    pub sound_works: bool,
    pub encodes_on_the_card: bool,
}

pub struct RunningServer {
    server: Server,
    ipc: IpcServer,
    started: Instant,
    sound_works: bool,
    encodes_on_the_card: bool,
}

impl RunningServer {
    pub fn start(setup: Setup) -> Result<RunningServer, String> {
        let port = setup.port;
        let link = UdpLink::listen(port)
            .map_err(|error| format!("could not listen on port {port}: {error}"))?;
        let mut server = Server::new(Connection::new(Box::new(link)))
            .map_err(|error| format!("could not start the encoders: {error:?}"))?;
        let encodes_on_the_card = show_games(&mut server, setup.software);
        let sound_works = use_sound_devices(&mut server);
        let socket_path = default_socket_path();
        let ipc = IpcServer::listen(&socket_path).map_err(|error| {
            format!(
                "could not open {} for games: {error}",
                socket_path.display()
            )
        })?;
        println!("yume-server is listening on UDP port {port}");
        println!("games can connect at {}", socket_path.display());
        Ok(RunningServer {
            server,
            ipc,
            started: Instant::now(),
            sound_works,
            encodes_on_the_card,
        })
    }

    pub fn step(&mut self) {
        let now = self.now();
        match self.server.step(now) {
            Ok(()) => {}
            Err(ServerError::Net(error)) => println!("network error: {error:?}"),
            Err(ServerError::Video(error)) => println!("video error: {error:?}"),
            Err(ServerError::Audio(error)) => println!("sound error: {error:?}"),
        }
        let game_events = self.ipc.answer_requests(&self.server.tracking(now));
        if let Err(error) = self.server.handle_game_events(game_events, now) {
            println!("could not pass a game's vibration on: {error:?}");
        }
    }

    pub fn report(&self) -> Report {
        let now = self.now();
        let tracking = self.server.tracking(now);
        Report {
            status: self.server.status(now),
            devices: self.server.device_status().cloned(),
            left_hand_tracked: tracking.left.pose.is_some(),
            right_hand_tracked: tracking.right.pose.is_some(),
            games: self.ipc.client_count(),
            showing_a_game: self.server.is_showing_a_game(),
            sound_works: self.sound_works,
            encodes_on_the_card: self.encodes_on_the_card,
        }
    }

    fn now(&self) -> PcTime {
        PcTime::from_nanos(self.started.elapsed().as_nanos() as u64)
    }
}

fn use_sound_devices(server: &mut Server) -> bool {
    match SoundDevices::open() {
        Ok(sound_devices) => {
            println!("the PC's sound goes to the HMD while one is connected");
            println!("the HMD's mic is the microphone called yumeVR-microphone");
            server.use_sound_devices(sound_devices);
            true
        }
        Err(why) => {
            println!("there is no sound and no mic: {why}");
            false
        }
    }
}

fn show_games(server: &mut Server, software: bool) -> bool {
    let on_the_card = if software {
        Err(String::from("yume-server was started with \"software\""))
    } else {
        compositor_and_card_encoder()
    };
    match on_the_card {
        Ok((compositor, card_encoder)) => {
            println!(
                "games are encoded on the graphics card at {HMD_PICTURE_WIDTH}x{HMD_PICTURE_HEIGHT}"
            );
            server.show_games_on_the_card(compositor, card_encoder);
            return true;
        }
        Err(why) => println!("the graphics card's encoder is not used: {why}"),
    }
    match Compositor::new(PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32) {
        Ok(compositor) => {
            println!("games are encoded on the processor at {PICTURE_WIDTH}x{PICTURE_HEIGHT}");
            server.show_games_with(compositor);
        }
        Err(error) => println!("games will not be shown, because Vulkan did not start: {error:?}"),
    }
    false
}

fn compositor_and_card_encoder() -> Result<(Compositor, CardEncoder), String> {
    let compositor = match Compositor::new(HMD_PICTURE_WIDTH, HMD_PICTURE_HEIGHT) {
        Ok(compositor) => compositor,
        Err(error) => return Err(format!("Vulkan did not start: {error:?}")),
    };
    let frame = match compositor.share_frame() {
        Ok(frame) => frame,
        Err(error) => return Err(format!("the frame could not be shared: {error:?}")),
    };
    let picture = CardPicture {
        width: frame.width,
        height: frame.height,
        vulkan_format: frame.vulkan_format,
        memory_size: frame.memory_size,
        memory_type: frame.memory_type,
        card: frame.card,
        file: frame.file,
    };
    match CardEncoder::for_card_picture(CARD_SETTINGS, picture) {
        Ok(card_encoder) => Ok((compositor, card_encoder)),
        Err(VideoError::NoCardEncoder(why)) => Err(why),
        Err(error) => Err(format!("{error:?}")),
    }
}
