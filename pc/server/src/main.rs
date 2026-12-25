use std::thread::sleep;
use std::time::{Duration, Instant};
use yume_net::DEFAULT_UDP_PORT;
use yume_server::{RunningServer, Setup, status_line};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const STATUS_INTERVAL: Duration = Duration::from_secs(1);
const SOFTWARE: &str = "software";

fn main() {
    let Some(port) = port_from_arguments() else {
        println!("usage: yume-server [port] [software]");
        return;
    };
    let setup = Setup {
        port,
        software: software_was_asked_for(),
    };
    let mut running = match RunningServer::start(setup) {
        Ok(running) => running,
        Err(why) => return println!("{why}"),
    };
    let mut last_status = Instant::now();
    loop {
        running.step();
        if last_status.elapsed() >= STATUS_INTERVAL {
            print_status(&running);
            last_status = Instant::now();
        }
        sleep(STEP_PAUSE);
    }
}

fn print_status(running: &RunningServer) {
    let report = running.report();
    let showing = match report.showing_a_game {
        true => "a game",
        false => "the test picture",
    };
    println!(
        "{} | games: {} | showing: {showing}",
        status_line(&report.status),
        report.games
    );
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
