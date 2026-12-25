mod mock;
mod movement;
mod sound;
mod window;

use mock::{Mock, MockError};
use std::net::{SocketAddr, ToSocketAddrs};
use std::thread::sleep;
use std::time::{Duration, Instant};
use window::PictureWindow;
use yume_common::HmdTime;
use yume_net::{Connection, DEFAULT_UDP_PORT, UdpLink};
use yume_pairing::{HmdSide, Pin, config_file, random_bytes, read_keys, write_keys};

const PAIR: &str = "pair";
const KEY_FILE: &str = "mock_hmd";
const STEP_PAUSE: Duration = Duration::from_millis(1);
const REPORT_INTERVAL_NANOS: u64 = 1_000_000_000;
const WINDOW_REFRESH_NANOS: u64 = 1_000_000_000 / 90;

fn main() {
    let Some(pc_address) = pc_address_from_arguments() else {
        println!(
            "usage: yume-mock [PC address, such as 192.168.1.20:{DEFAULT_UDP_PORT}] [picture.ppm] [mic.wav] [muted] [pair] [still]"
        );
        return;
    };
    let picture_path = argument_ending_with(".ppm");
    let link = match UdpLink::connect(pc_address) {
        Ok(link) => link,
        Err(error) => {
            println!("could not open a UDP socket: {error}");
            return;
        }
    };
    let mut mock = match Mock::new(Connection::new(Box::new(link))) {
        Ok(mock) => mock,
        Err(MockError::Video(error)) => {
            return println!("could not start the video decoder: {error:?}");
        }
        Err(MockError::Audio(error)) => {
            return println!("could not start the sound decoder: {error:?}");
        }
    };
    if let Some(mic_path) = argument_ending_with(".wav") {
        match sound_from(&mic_path) {
            Ok(sound) => mock.speak(&sound),
            Err(why) => return println!("could not use {mic_path}: {why}"),
        }
    }
    mock.set_muted(std::env::args().any(|argument| argument == "muted"));
    mock.stand_still(std::env::args().any(|argument| argument == "still"));
    if std::env::args().any(|argument| argument == PAIR) {
        mock.talk_only_sealed(hmd_side_from_the_key_file());
    }
    println!("yume-mock is sending poses to {pc_address}");
    run(mock, picture_path);
}

fn hmd_side_from_the_key_file() -> HmdSide {
    match read_keys(&config_file(KEY_FILE)).first() {
        Some(stored) => {
            println!("this mock has paired before, so it asks for no PIN");
            HmdSide::new(stored.hmd_id, Some(stored.key))
        }
        None => HmdSide::new(random_bytes(), None),
    }
}

fn show_pairing_news(mock: &mut Mock, pin_shown: &mut Option<Pin>) {
    let pin = mock.pin_to_show();
    if pin != *pin_shown
        && let Some(pin) = pin
    {
        println!("type this PIN on the PC: {}", pin.as_text());
    }
    *pin_shown = pin;
    let Some(new_pairing) = mock.take_new_pairing() else {
        return;
    };
    let path = config_file(KEY_FILE);
    match write_keys(&path, &[new_pairing]) {
        Ok(()) => println!("paired with the PC, the key is in {}", path.display()),
        Err(error) => println!("paired, but could not save the key: {error}"),
    }
}

fn argument_ending_with(ending: &str) -> Option<String> {
    std::env::args()
        .skip(1)
        .find(|argument| argument.ends_with(ending))
}

fn sound_from(path: &str) -> Result<yume_audio::Sound, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    yume_audio::read_wav(&bytes).map_err(|error| format!("{error:?}"))
}

fn pc_address_from_arguments() -> Option<SocketAddr> {
    let is_an_address = |argument: &String| {
        !argument.ends_with(".ppm")
            && !argument.ends_with(".wav")
            && argument != "muted"
            && argument != "still"
            && argument != PAIR
    };
    let address = match std::env::args().skip(1).find(is_an_address) {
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
    let mut pin_shown = None;
    loop {
        let now = HmdTime::from_nanos(started.elapsed().as_nanos() as u64);
        if let Err(error) = mock.step(now) {
            println!("network error: {error:?}");
        }
        show_pairing_news(&mut mock, &mut pin_shown);
        if now.nanos_since(last_report) >= REPORT_INTERVAL_NANOS {
            println!("{}", report_line(&mock, now));
            save_newest_picture(&mock, &picture_path);
            last_report = now;
        }
        if now.nanos_since(last_refresh) >= WINDOW_REFRESH_NANOS {
            last_refresh = now;
            if !refresh_window(&mut window, &mut mock) {
                return;
            }
        }
        sleep(STEP_PAUSE);
    }
}

fn report_line(mock: &Mock, now: HmdTime) -> String {
    let pc = match (mock.is_connected(now), mock.is_sealed()) {
        (true, true) => "connected, sealed",
        (true, false) => "connected",
        (false, _) => "none",
    };
    let size = match mock.newest_picture() {
        Some(picture) => format!("{}x{}", picture.width(), picture.height()),
        None => String::from("none yet"),
    };
    format!(
        "PC: {pc} | poses sent: {} | pictures shown: {} | picture: {size} | broken frames: {} | incomplete frames: {} | vibrations: {} | sound: {:.0} Hz, loudness {:.0}, gaps covered {} | mic pieces sent: {}",
        mock.poses_sent(),
        mock.pictures_shown(),
        mock.broken_frames(),
        mock.incomplete_frames(),
        mock.vibrations(),
        mock.sound().pitch_heard(),
        mock.sound().loudness_heard(),
        mock.sound().gaps_covered(),
        mock.mic_pieces_sent(),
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

fn refresh_window(window: &mut Option<PictureWindow>, mock: &mut Mock) -> bool {
    let Some(open_window) = window else {
        return true;
    };
    if open_window.wants_to_close() {
        return false;
    }
    mock.hold_keys(open_window.held_keys());
    if let Err(error) = open_window.show(mock.newest_picture()) {
        println!("the window stopped working: {error}");
        *window = None;
    }
    true
}
