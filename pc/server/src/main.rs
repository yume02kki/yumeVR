mod server;
mod status;

use server::Server;
use std::thread::sleep;
use std::time::{Duration, Instant};
use yume_common::PcTime;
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
    println!("yume-server is listening on UDP port {port}");
    run(Server::new(Connection::new(Box::new(link))));
}

fn port_from_arguments() -> Option<u16> {
    match std::env::args().nth(1) {
        Some(argument) => argument.parse().ok(),
        None => Some(DEFAULT_UDP_PORT),
    }
}

fn run(mut server: Server) {
    let started = Instant::now();
    let mut last_status = PcTime::from_nanos(0);
    loop {
        let now = PcTime::from_nanos(started.elapsed().as_nanos() as u64);
        if let Err(error) = server.step(now) {
            println!("network error: {error:?}");
        }
        if now.nanos_since(last_status) >= STATUS_INTERVAL_NANOS {
            println!("{}", status::status_line(&server.status(now)));
            last_status = now;
        }
        sleep(STEP_PAUSE);
    }
}
