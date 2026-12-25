//! A yumeVR plugin that lines up Vive trackers with the HMD's room. Hold a tracker against a
//! controller, wave them around together, and it works out the turn and the shift between the
//! base stations' room and the HMD's room. docs/plugins.md explains the lines.

mod calibrator;
mod fit;
mod maths;

use calibrator::Calibrator;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const SAVED_IN: &str = ".config/yumevr/space-calibration";

fn main() {
    let home = std::env::var_os("HOME").unwrap_or_default();
    let mut calibrator = Calibrator::new(Some(PathBuf::from(home).join(SAVED_IN)));
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else {
            return;
        };
        let Some(answer) = calibrator.hear(&line) else {
            continue;
        };
        if writeln!(output, "{answer}").is_err() || output.flush().is_err() {
            return;
        }
    }
}
