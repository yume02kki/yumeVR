use crate::fit::{FEWEST_SAMPLES, Fit, NoFit, Sample, fit};
use crate::maths::{Place, Turn, Vector};
use std::collections::VecDeque;
use std::path::PathBuf;

/// The devices of the HMD one can hold a tracker against: the word in the lines, then the
/// words on the button.
const SOURCES: [(&str, &str); 3] = [("head", "HMD"), ("left", "Left"), ("right", "Right")];
const TRACKERS: [&str; 3] = ["waist", "left_foot", "right_foot"];
/// The HMD reports about 90 times a second, so this takes ten samples a second.
const FRAMES_BETWEEN_SAMPLES: u32 = 9;
const SAMPLES_WANTED: usize = 100;
/// While it keeps going, it fits again this often.
const FRAMES_BETWEEN_FITS: u32 = 90;
/// A fit that leaves the samples further off than this, in metres, is not used.
const GOOD_ENOUGH: f64 = 0.03;

const SOURCE_BUTTON: usize = 0;
const TRACKER_BUTTON: usize = 1;
const KEEP_GOING_BUTTON: usize = 2;
const START_BUTTON: usize = 3;
const CLEAR_BUTTON: usize = 4;

pub struct Calibrator {
    saved_in: Option<PathBuf>,
    sources: [Option<Place>; SOURCES.len()],
    trackers: [Option<Place>; TRACKERS.len()],
    source: usize,
    tracker: usize,
    /// Off: sample once and stop. On: keep sampling and fitting until stopped.
    keeps_going: bool,
    is_sampling: bool,
    samples: VecDeque<Sample>,
    frames: u32,
    found: Option<(Turn, Vector)>,
    says: String,
}

fn place_from(numbers: &str) -> Option<Place> {
    let mut read = [0.0; 7];
    let mut words = numbers.split_whitespace();
    for number in &mut read {
        *number = words.next()?.parse().ok()?;
    }
    let [x, y, z, turn_x, turn_y, turn_z, turn_w] = read;
    let turn = Turn {
        x: turn_x,
        y: turn_y,
        z: turn_z,
        w: turn_w,
    };
    Some(Place {
        at: [x, y, z],
        turn,
    })
}

fn words_for(turn: Turn, shift: Vector) -> String {
    let [x, y, z] = shift;
    let Turn {
        x: turn_x,
        y: turn_y,
        z: turn_z,
        w: turn_w,
    } = turn;
    format!("{x:.5} {y:.5} {z:.5} {turn_x:.6} {turn_y:.6} {turn_z:.6} {turn_w:.6}")
}

fn tracked(place: Option<Place>) -> &'static str {
    match place {
        Some(_) => "tracked",
        None => "not tracked",
    }
}

impl Calibrator {
    /// What was found the last time is read from the file, if there is one.
    pub fn new(saved_in: Option<PathBuf>) -> Calibrator {
        let saved = saved_in
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|words| place_from(&words));
        let says = match saved {
            Some(_) => "Lined up, from the last time.",
            None => "Hold a tracker against the source, then press Start.",
        };
        Calibrator {
            saved_in,
            sources: [None; SOURCES.len()],
            trackers: [None; TRACKERS.len()],
            source: 1,
            tracker: 0,
            keeps_going: false,
            is_sampling: false,
            samples: VecDeque::new(),
            frames: 0,
            found: saved.map(|place| (place.turn.one_long(), place.at)),
            says: String::from(says),
        }
    }

    /// Takes one line from yumeVR. The answer comes after the line `frame`.
    pub fn hear(&mut self, line: &str) -> Option<String> {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        for (place, (word, _)) in SOURCES.iter().enumerate() {
            if first == *word {
                self.sources[place] = place_from(rest);
            }
        }
        for (place, word) in TRACKERS.iter().enumerate() {
            if first == *word {
                self.trackers[place] = place_from(rest);
            }
        }
        match first {
            "pressed" => self.press(rest.trim().parse().ok()?),
            "frame" => {
                self.sample();
                return Some(self.answer());
            }
            _ => {}
        }
        None
    }

    fn press(&mut self, button: usize) {
        match button {
            SOURCE_BUTTON => self.source = (self.source + 1) % SOURCES.len(),
            TRACKER_BUTTON => self.tracker = (self.tracker + 1) % TRACKERS.len(),
            KEEP_GOING_BUTTON => self.keeps_going = !self.keeps_going,
            START_BUTTON => self.start_or_stop(),
            CLEAR_BUTTON => self.clear(),
            _ => return,
        }
        if button != START_BUTTON {
            self.samples.clear();
        }
    }

    fn start_or_stop(&mut self) {
        self.is_sampling = !self.is_sampling;
        self.samples.clear();
        self.frames = 0;
        self.says = String::from(match self.is_sampling {
            true => "Wave them around together and turn them every way.",
            false => "Stopped.",
        });
    }

    fn clear(&mut self) {
        self.found = None;
        self.is_sampling = false;
        self.says = String::from("Cleared. The trackers are where the base stations see them.");
        if let Some(file) = &self.saved_in {
            let _ = std::fs::remove_file(file);
        }
    }

    fn sample(&mut self) {
        if !self.is_sampling {
            return;
        }
        self.frames += 1;
        if self.frames.is_multiple_of(FRAMES_BETWEEN_SAMPLES) {
            self.take_a_sample();
        }
        let is_full = self.samples.len() >= SAMPLES_WANTED;
        match self.keeps_going {
            false if is_full => {
                self.is_sampling = false;
                self.fit_the_samples();
            }
            true if self.frames.is_multiple_of(FRAMES_BETWEEN_FITS) => {
                if self.samples.len() >= FEWEST_SAMPLES {
                    self.fit_the_samples();
                }
            }
            _ => {}
        }
    }

    fn take_a_sample(&mut self) {
        let (Some(reference), Some(tracker)) =
            (self.sources[self.source], self.trackers[self.tracker])
        else {
            return;
        };
        self.samples.push_back(Sample { reference, tracker });
        if self.samples.len() > SAMPLES_WANTED {
            self.samples.pop_front();
        }
        if !self.keeps_going {
            let percent = self.samples.len() * 100 / SAMPLES_WANTED;
            self.says = format!("Wave them around together and turn them every way. {percent}%");
        }
    }

    fn fit_the_samples(&mut self) {
        let samples: Vec<Sample> = self.samples.iter().copied().collect();
        match fit(&samples) {
            Ok(found) if found.off_by <= GOOD_ENOUGH => self.take(found),
            Ok(found) => {
                let off_by = found.off_by * 100.0;
                self.says = format!(
                    "Bad fit, off by {off_by:.0} cm, so it is not used. Hold them tight together."
                );
            }
            Err(NoFit::TooFewSamples) => {
                self.says = String::from("Too few samples. Are both devices tracked?");
            }
            Err(NoFit::TurnedTooLittle) => {
                self.says = String::from("They turned too little. Turn them every way.");
            }
        }
    }

    fn take(&mut self, found: Fit) {
        self.found = Some((found.turn, found.shift));
        let off_by = found.off_by * 1000.0;
        self.says = format!("Lined up. Off by {off_by:.0} mm.");
        if let Some(file) = &self.saved_in {
            let words = words_for(found.turn, found.shift);
            if let Err(error) = std::fs::write(file, words) {
                eprintln!("could not save the calibration: {error}");
            }
        }
    }

    fn answer(&self) -> String {
        let (turn, shift) = self.found.unwrap_or((Turn::NONE, [0.0; 3]));
        let change = words_for(turn, shift);
        let mut answer = String::new();
        for tracker in TRACKERS {
            answer += &format!("device {tracker} {change}\n");
        }
        answer + &self.page()
    }

    fn page(&self) -> String {
        let (_, source) = SOURCES[self.source];
        let tracker = self.tracker + 1;
        let source_is = tracked(self.sources[self.source]);
        let tracker_is = tracked(self.trackers[self.tracker]);
        let keeps_going = match self.keeps_going {
            true => "Continuous: On",
            false => "Continuous: Off",
        };
        let start = match self.is_sampling {
            true => "Stop",
            false => "Start",
        };
        let says = &self.says;
        format!(
            "page\nline {says}\nline Source {source}: {source_is}. Tracker {tracker}: {tracker_is}.\n\
             button Source: {source}\nbutton Tracker: {tracker}\nbutton {keeps_going}\n\
             button {start}\nbutton Clear\ndone"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::tests::{sample_at, tilted_turn};
    use crate::maths::{length, minus, plus};

    const SHIFT: Vector = [1.5, -0.1, -2.25];

    fn words(place: Place) -> String {
        words_for(place.turn, place.at)
    }

    /// One frame with a tracker held on the left controller. `rooms` is how the trackers' room
    /// really lies in the HMD's room.
    fn frame(calibrator: &mut Calibrator, moment: usize, rooms: Turn, tracker: &str) -> String {
        let sample = sample_at(moment, rooms, SHIFT, true);
        calibrator.hear(&format!("left {}", words(sample.reference)));
        calibrator.hear(&format!("{tracker} {}", words(sample.tracker)));
        calibrator.hear("frame").unwrap()
    }

    fn wave(calibrator: &mut Calibrator, frames: usize, rooms: Turn, tracker: &str) -> String {
        let mut answer = String::new();
        for moment in 0..frames {
            answer = frame(calibrator, moment, rooms, tracker);
        }
        answer
    }

    fn change_for(answer: &str, tracker: &str) -> Place {
        let start = format!("device {tracker} ");
        let line = answer
            .lines()
            .find(|line| line.starts_with(&start))
            .unwrap();
        place_from(&line[start.len()..]).unwrap()
    }

    fn is_right(change: Place, rooms: Turn) -> bool {
        let a_place = [0.4, 1.0, -0.7];
        let wanted = plus(rooms.turn(a_place), SHIFT);
        let got = plus(change.turn.turn(a_place), change.at);
        length(minus(wanted, got)) < 0.001
    }

    #[test]
    fn before_anything_is_found_the_trackers_are_left_alone() {
        let mut calibrator = Calibrator::new(None);

        let answer = frame(&mut calibrator, 0, Turn::NONE, "waist");

        assert!(answer.starts_with("device waist 0.00000 0.00000 0.00000 0.000000"));
        assert!(answer.contains("button Start"));
        assert!(answer.ends_with("done"));
    }

    #[test]
    fn waving_a_tracker_on_the_controller_lines_up_all_three_trackers() {
        let rooms = tilted_turn(2.1, 0.05);
        let mut calibrator = Calibrator::new(None);
        calibrator.hear("pressed 3");

        let answer = wave(&mut calibrator, 900, rooms, "waist");

        assert!(answer.contains("line Lined up."), "{answer}");
        assert!(answer.contains("button Start"));
        for tracker in TRACKERS {
            assert!(is_right(change_for(&answer, tracker), rooms));
        }
    }

    #[test]
    fn the_buttons_choose_the_source_and_the_tracker() {
        let mut calibrator = Calibrator::new(None);
        calibrator.hear("pressed 0");
        calibrator.hear("pressed 1");

        let answer = frame(&mut calibrator, 0, Turn::NONE, "left_foot");

        assert!(answer.contains("button Source: Right"));
        assert!(answer.contains("button Tracker: 2"));
        assert!(answer.contains("Source Right: not tracked. Tracker 2: tracked."));
    }

    #[test]
    fn nothing_is_found_while_the_chosen_tracker_is_not_tracked() {
        let mut calibrator = Calibrator::new(None);
        calibrator.hear("pressed 1");
        calibrator.hear("pressed 3");

        let answer = wave(&mut calibrator, 900, tilted_turn(2.1, 0.05), "waist");

        assert!(answer.contains("button Stop"));
        assert!(length(change_for(&answer, "waist").at) == 0.0);
    }

    #[test]
    fn continuous_keeps_going_and_follows_a_room_that_changes() {
        let (before, after) = (tilted_turn(2.1, 0.05), tilted_turn(0.4, 0.1));
        let mut calibrator = Calibrator::new(None);
        calibrator.hear("pressed 2");
        calibrator.hear("pressed 3");

        let first = wave(&mut calibrator, 900, before, "waist");
        let second = wave(&mut calibrator, 1800, after, "waist");

        assert!(first.contains("button Continuous: On"));
        assert!(first.contains("button Stop"));
        assert!(is_right(change_for(&first, "waist"), before));
        assert!(is_right(change_for(&second, "waist"), after));
    }

    #[test]
    fn what_was_found_is_kept_for_the_next_time_until_it_is_cleared() {
        let rooms = tilted_turn(2.1, 0.05);
        let file = std::env::temp_dir().join(format!("yume-calibration-{}", std::process::id()));
        let mut calibrator = Calibrator::new(Some(file.clone()));
        calibrator.hear("pressed 3");
        wave(&mut calibrator, 900, rooms, "waist");

        let mut next_time = Calibrator::new(Some(file.clone()));
        let kept = frame(&mut next_time, 0, rooms, "waist");
        next_time.hear("pressed 4");
        let cleared = frame(&mut next_time, 1, rooms, "waist");

        assert!(is_right(change_for(&kept, "waist"), rooms));
        assert!(length(change_for(&cleared, "waist").at) == 0.0);
        assert!(!file.exists());
    }
}
