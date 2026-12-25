mod games;
mod server;
mod status;
mod test_picture;
mod video_stream;

use server::{Server, ServerError};
use std::thread::sleep;
use std::time::{Duration, Instant};
use test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use yume_common::PcTime;
use yume_compositor::Compositor;
use yume_ipc::{IpcServer, default_socket_path};
use yume_net::{Connection, DEFAULT_UDP_PORT, UdpLink};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const STATUS_INTERVAL_NANOS: u64 = 1_000_000_000;

fn main() {
    let Some(port) = port_from_arguments() else {
        println!("usage: yume-server [port]");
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
            println!("could not start the video encoder: {error:?}");
            return;
        }
    };
    match Compositor::new(PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32) {
        Ok(compositor) => server.show_games_with(compositor),
        Err(error) => println!("games will not be shown, because Vulkan did not start: {error:?}"),
    }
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

fn port_from_arguments() -> Option<u16> {
    match std::env::args().nth(1) {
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
