mod mock;
mod movement;
mod window;

use mock::Mock;
use std::net::{SocketAddr, ToSocketAddrs};
use std::thread::sleep;
use std::time::{Duration, Instant};
use window::PictureWindow;
use yume_common::HmdTime;
use yume_net::{Connection, DEFAULT_UDP_PORT, UdpLink};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const REPORT_INTERVAL_NANOS: u64 = 1_000_000_000;
const WINDOW_REFRESH_NANOS: u64 = 1_000_000_000 / 90;

fn main() {
    let Some(pc_address) = pc_address_from_arguments() else {
        println!(
            "usage: yume-mock [PC address, such as 192.168.1.20:{DEFAULT_UDP_PORT}] [picture.ppm]"
        );
        return;
    };
    let picture_path = std::env::args().nth(2);
    let link = match UdpLink::connect(pc_address) {
        Ok(link) => link,
        Err(error) => {
            println!("could not open a UDP socket: {error}");
            return;
        }
    };
    let mock = match Mock::new(Connection::new(Box::new(link))) {
        Ok(mock) => mock,
        Err(error) => {
            println!("could not start the video decoder: {error:?}");
            return;
        }
    };
    println!("yume-mock is sending poses to {pc_address}");
    run(mock, picture_path);
}

fn pc_address_from_arguments() -> Option<SocketAddr> {
    let address = match std::env::args().nth(1) {
        Some(argument) => argument,
        None => format!("127.0.0.1:{DEFAULT_UDP_PORT}"),
    };
    address.to_socket_addrs().ok()?.next()
}

fn run(mut mock: Mock, picture_path: Option<String>) {
    let started = Instant::now();
    let mut last_report = HmdTime::from_nanos(0);
    let mut last_refresh = HmdTime::from_nanos(0);
    let mut window = open_window();
    loop {
        let now = HmdTime::from_nanos(started.elapsed().as_nanos() as u64);
        if let Err(error) = mock.step(now) {
            println!("network error: {error:?}");
        }
        if now.nanos_since(last_report) >= REPORT_INTERVAL_NANOS {
            println!("{}", report_line(&mock, now));
            save_newest_picture(&mock, &picture_path);
            last_report = now;
        }
        if now.nanos_since(last_refresh) >= WINDOW_REFRESH_NANOS {
            last_refresh = now;
            if !refresh_window(&mut window, &mock) {
                return;
            }
        }
        sleep(STEP_PAUSE);
    }
}

fn report_line(mock: &Mock, now: HmdTime) -> String {
    let pc = if mock.is_connected(now) {
        "connected"
    } else {
        "none"
    };
    let size = match mock.newest_picture() {
        Some(picture) => format!("{}x{}", picture.width(), picture.height()),
        None => String::from("none yet"),
    };
    format!(
        "PC: {pc} | poses sent: {} | pictures shown: {} | picture: {size} | broken frames: {} | incomplete frames: {} | vibrations: {}",
        mock.poses_sent(),
        mock.pictures_shown(),
        mock.broken_frames(),
        mock.incomplete_frames(),
        mock.vibrations(),
    )
}

fn save_newest_picture(mock: &Mock, picture_path: &Option<String>) {
    let (Some(picture), Some(path)) = (mock.newest_picture(), picture_path) else {
        return;
    };
    let mut bytes = format!("P6\n{} {}\n255\n", picture.width(), picture.height()).into_bytes();
    bytes.extend_from_slice(picture.rgb());
    if let Err(error) = std::fs::write(path, bytes) {
        println!("could not save the picture to {path}: {error}");
    }
}

fn open_window() -> Option<PictureWindow> {
    match PictureWindow::open() {
        Ok(window) => Some(window),
        Err(error) => {
            println!("running without a window: {error}");
            None
        }
    }
}

fn refresh_window(window: &mut Option<PictureWindow>, mock: &Mock) -> bool {
    let Some(open_window) = window else {
        return true;
    };
    if open_window.wants_to_close() {
        return false;
    }
    if let Err(error) = open_window.show(mock.newest_picture()) {
        println!("the window stopped working: {error}");
        *window = None;
    }
    true
}
