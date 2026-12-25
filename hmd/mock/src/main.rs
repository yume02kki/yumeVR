mod mock;
mod movement;

use mock::Mock;
use std::net::{SocketAddr, ToSocketAddrs};
use std::thread::sleep;
use std::time::{Duration, Instant};
use yume_common::HmdTime;
use yume_net::{Connection, DEFAULT_UDP_PORT, UdpLink};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const REPORT_INTERVAL_NANOS: u64 = 1_000_000_000;

fn main() {
    let Some(pc_address) = pc_address_from_arguments() else {
        println!("usage: yume-mock [PC address, such as 192.168.1.20:{DEFAULT_UDP_PORT}]");
        return;
    };
    let link = match UdpLink::connect(pc_address) {
        Ok(link) => link,
        Err(error) => {
            println!("could not open a UDP socket: {error}");
            return;
        }
    };
    println!("yume-mock is sending poses to {pc_address}");
    run(Mock::new(Connection::new(Box::new(link))));
}

fn pc_address_from_arguments() -> Option<SocketAddr> {
    let address = match std::env::args().nth(1) {
        Some(argument) => argument,
        None => format!("127.0.0.1:{DEFAULT_UDP_PORT}"),
    };
    address.to_socket_addrs().ok()?.next()
}

fn run(mut mock: Mock) {
    let started = Instant::now();
    let mut last_report = HmdTime::from_nanos(0);
    loop {
        let now = HmdTime::from_nanos(started.elapsed().as_nanos() as u64);
        if let Err(error) = mock.step(now) {
            println!("network error: {error:?}");
        }
        if now.nanos_since(last_report) >= REPORT_INTERVAL_NANOS {
            println!("{}", report_line(&mock, now));
            last_report = now;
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
    format!("PC: {pc} | poses sent: {}", mock.poses_sent())
}
