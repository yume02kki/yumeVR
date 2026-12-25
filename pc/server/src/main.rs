use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};
use yume_net::DEFAULT_UDP_PORT;
use yume_server::{RunningServer, Setup, status_line};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const STATUS_INTERVAL: Duration = Duration::from_secs(1);
const SOFTWARE: &str = "software";
const ONLY_PAIRED: &str = "only-paired";
const PRETEND_TRACKERS: &str = "pretend-trackers";
const VIVE_TRACKERS: &str = "vive-trackers";

fn main() {
    let Some(port) = port_from_arguments() else {
        println!(
            "usage: yume-server [port] [software] [only-paired] [pretend-trackers] [vive-trackers]"
        );
        return;
    };
    let setup = Setup {
        port,
        software: was_asked_for(SOFTWARE),
        only_paired_hmds: was_asked_for(ONLY_PAIRED),
        pretend_trackers: was_asked_for(PRETEND_TRACKERS),
        vive_trackers: was_asked_for(VIVE_TRACKERS),
    };
    let mut running = match RunningServer::start(setup) {
        Ok(running) => running,
        Err(why) => return println!("{why}"),
    };
    let typed_lines = lines_typed_in_the_terminal();
    let mut was_waiting_for_a_pin = false;
    let mut last_status = Instant::now();
    loop {
        running.step();
        let waiting_for_a_pin = running.report().pairing.waiting_for_a_pin;
        if waiting_for_a_pin && !was_waiting_for_a_pin {
            println!("an HMD asks to pair: type the PIN it shows and press Enter");
        }
        was_waiting_for_a_pin = waiting_for_a_pin;
        if let Ok(line) = typed_lines.try_recv()
            && !running.type_pin(&line)
        {
            println!("a PIN is 4 digits");
        }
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
    let sealed = match report.pairing.sealed {
        true => " | sealed",
        false => "",
    };
    println!(
        "{}{sealed} | games: {} | showing: {showing}",
        status_line(&report.status),
        report.games
    );
}

fn lines_typed_in_the_terminal() -> Receiver<String> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    receiver
}

fn was_asked_for(word: &str) -> bool {
    std::env::args().skip(1).any(|argument| argument == word)
}

fn port_from_arguments() -> Option<u16> {
    let mut others = std::env::args().skip(1).filter(|argument| {
        ![SOFTWARE, ONLY_PAIRED, PRETEND_TRACKERS, VIVE_TRACKERS].contains(&argument.as_str())
    });
    match others.next() {
        Some(argument) => argument.parse().ok(),
        None => Some(DEFAULT_UDP_PORT),
    }
}
