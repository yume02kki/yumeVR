use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};
use yume_server::{Report, RunningServer, Setup};

const STEP_PAUSE: Duration = Duration::from_millis(1);
const REPORT_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Shared {
    pub report: Option<Report>,
    pub problem: Option<String>,
}

pub type SharedWithWindow = Arc<Mutex<Shared>>;

pub fn start(setup: Setup) -> SharedWithWindow {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let for_the_thread = shared.clone();
    std::thread::spawn(move || run(setup, for_the_thread));
    shared
}

pub fn locked(shared: &SharedWithWindow) -> MutexGuard<'_, Shared> {
    match shared.lock() {
        Ok(shared) => shared,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn run(setup: Setup, shared: SharedWithWindow) {
    let mut running = match RunningServer::start(setup) {
        Ok(running) => running,
        Err(why) => {
            println!("{why}");
            locked(&shared).problem = Some(why);
            return;
        }
    };
    let mut last_report = Instant::now();
    loop {
        running.step();
        if last_report.elapsed() >= REPORT_INTERVAL {
            locked(&shared).report = Some(running.report());
            last_report = Instant::now();
        }
        sleep(STEP_PAUSE);
    }
}
