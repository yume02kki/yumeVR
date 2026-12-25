mod games;
mod server;
mod sound;
mod sound_devices;
mod status;
mod test_picture;
mod video_stream;

use server::{Server, ServerError};
use sound_devices::SoundDevices;
use std::thread::sleep;
use std::time::{Duration, Instant};
use test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use video_stream::{CARD_SETTINGS, HMD_PICTURE_HEIGHT, HMD_PICTURE_WIDTH};
use yume_common::PcTime;
use yume_compositor::Compositor;
use yume_ipc::{IpcServer, default_socket_path};
use yume_net::{Connection, DEFAULT_UDP_PORT, UdpLink};
use yume_video::{CardEncoder, CardPicture, VideoError};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const STATUS_INTERVAL_NANOS: u64 = 1_000_000_000;
const SOFTWARE: &str = "software";

fn main() {
    let Some(port) = port_from_arguments() else {
        println!("usage: yume-server [port] [software]");
        return;
    };
    let link = match UdpLink::listen(port) {
        Ok(link) => link,
        Err(error) => {
            println!("could not listen on port {port}: {error}");
            return;
        }
    };
    let mut server = match Server::new(Connection::new(Box::new(link))) {
        Ok(server) => server,
        Err(error) => {
            println!("could not start the encoders: {error:?}");
            return;
        }
    };
    show_games(&mut server);
    use_sound_devices(&mut server);
    let socket_path = default_socket_path();
    let ipc = match IpcServer::listen(&socket_path) {
        Ok(ipc) => ipc,
        Err(error) => {
            println!(
                "could not open {} for games: {error}",
                socket_path.display()
            );
            return;
        }
    };
    println!("yume-server is listening on UDP port {port}");
    println!("games can connect at {}", socket_path.display());
    run(server, ipc);
}

fn use_sound_devices(server: &mut Server) {
    match SoundDevices::open() {
        Ok(sound_devices) => {
            println!("the PC's sound goes to the HMD while one is connected");
            println!("the HMD's mic is the microphone called yumeVR-microphone");
            server.use_sound_devices(sound_devices);
        }
        Err(why) => println!("there is no sound and no mic: {why}"),
    }
}

fn show_games(server: &mut Server) {
    let on_the_card = if software_was_asked_for() {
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
            return;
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

fn software_was_asked_for() -> bool {
    std::env::args()
        .skip(1)
        .any(|argument| argument == SOFTWARE)
}

fn port_from_arguments() -> Option<u16> {
    let mut others = std::env::args()
        .skip(1)
        .filter(|argument| argument != SOFTWARE);
    match others.next() {
        Some(argument) => argument.parse().ok(),
        None => Some(DEFAULT_UDP_PORT),
    }
}

fn run(mut server: Server, mut ipc: IpcServer) {
    let started = Instant::now();
    let mut last_status = PcTime::from_nanos(0);
    loop {
        let now = PcTime::from_nanos(started.elapsed().as_nanos() as u64);
        match server.step(now) {
            Ok(()) => {}
            Err(ServerError::Net(error)) => println!("network error: {error:?}"),
            Err(ServerError::Video(error)) => println!("video error: {error:?}"),
            Err(ServerError::Audio(error)) => println!("sound error: {error:?}"),
        }
        let game_events = ipc.answer_requests(&server.tracking(now));
        if let Err(error) = server.handle_game_events(game_events, now) {
            println!("could not pass a game's vibration on: {error:?}");
        }
        if now.nanos_since(last_status) >= STATUS_INTERVAL_NANOS {
            let games = ipc.client_count();
            let showing = match server.is_showing_a_game() {
                true => "a game",
                false => "the test picture",
            };
            println!(
                "{} | games: {games} | showing: {showing}",
                status::status_line(&server.status(now))
            );
            last_status = now;
        }
        sleep(STEP_PAUSE);
    }
}
