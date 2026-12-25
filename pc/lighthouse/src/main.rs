//! Prints where the Vive trackers are, one line for each new position. yume-server starts this
//! program and reads the lines. libsurvive does the tracking, and README.md says how to get it.
//! It ends when its input closes, so it never outlives the program that started it.

mod survive;

use std::io::{self, Read, Write};
use survive::{Survive, TrackerPose};

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    end_when_the_input_closes();
    let Some(mut survive) = Survive::start(&arguments) else {
        eprintln!("yume-lighthouse: libsurvive did not start");
        return;
    };
    let mut output = io::stdout().lock();
    while survive.wait_for_news() {
        while let Some(tracker) = survive.next_moved_tracker() {
            let line = line_for(&tracker);
            if writeln!(output, "{line}").is_err() || output.flush().is_err() {
                return;
            }
        }
    }
}

/// yume-server holds the other end of our input. When yume-server is gone, however it went, the
/// input closes. Staying on would keep the trackers from the next yume-server.
fn end_when_the_input_closes() {
    std::thread::spawn(|| {
        let mut never_used = Vec::new();
        let _ = io::stdin().lock().read_to_end(&mut never_used);
        std::process::exit(0);
    });
}

/// libsurvive counts z as up and writes a rotation as w x y z. yumeVR counts y as up, with -z
/// forward, and writes x y z w. Turning the axes this way keeps left and right as they are.
fn line_for(tracker: &TrackerPose) -> String {
    let [x, y, z] = tracker.position;
    let [w, turn_x, turn_y, turn_z] = tracker.rotation;
    format!(
        "tracker {} {x} {z} {} {turn_x} {turn_z} {} {w}",
        tracker.serial, -y, -turn_y
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_in_libsurvive_is_up_in_yumevr_and_forward_stays_forward() {
        let tracker = TrackerPose {
            serial: String::from("LHR-1"),
            position: [1.0, 2.0, 3.0],
            rotation: [1.0, 0.0, 0.0, 0.0],
        };

        assert_eq!(line_for(&tracker), "tracker LHR-1 1 3 -2 0 0 -0 1");
    }

    #[test]
    fn a_turn_around_up_stays_a_turn_around_up() {
        let tracker = TrackerPose {
            serial: String::from("LHR-1"),
            position: [0.0, 0.0, 0.0],
            rotation: [0.5, 0.0, 0.0, 0.5],
        };

        assert_eq!(line_for(&tracker), "tracker LHR-1 0 0 -0 0 0.5 -0 0.5");
    }
}
