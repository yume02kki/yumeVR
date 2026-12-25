//! Finds how the trackers' room lies in the HMD's room, from a tracker and a controller that
//! were held together and waved around.

use crate::maths::{Place, Turn, Vector, length, minus, plus};

/// Fewer samples than this are not worth a try.
pub const FEWEST_SAMPLES: usize = 20;
/// Two samples only help with the turn when the hand turned at least this far between them.
/// This is the sine of half the angle, so about 17 degrees.
const SMALLEST_TURN_THAT_HELPS: f64 = 0.15;
const ROUNDS_OF_GUESSING: usize = 500;
/// A sum this small while solving means the hand did not turn in enough directions.
const TOO_SMALL_TO_DIVIDE_BY: f64 = 1e-6;

/// The same moment seen in both rooms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// A device of the HMD, in the HMD's room.
    pub reference: Place,
    /// The tracker held against it, in the trackers' room.
    pub tracker: Place,
}

/// A place in the trackers' room is turned by `turn` and then moved by `shift` to get it in the
/// HMD's room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub turn: Turn,
    pub shift: Vector,
    /// How far the samples are off after the fit, in metres. Small means a good fit.
    pub off_by: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoFit {
    TooFewSamples,
    TurnedTooLittle,
}

pub fn fit(samples: &[Sample]) -> Result<Fit, NoFit> {
    if samples.len() < FEWEST_SAMPLES {
        return Err(NoFit::TooFewSamples);
    }
    let turn = turn_between_the_rooms(samples)?;
    let (shift, tracker_from_reference) = shift_between_the_rooms(samples, turn)?;
    let mut sum_of_squares = 0.0;
    for sample in samples {
        let from_the_tracker = plus(turn.turn(sample.tracker.at), shift);
        let offset = sample.reference.turn.turn(tracker_from_reference);
        let from_the_reference = plus(sample.reference.at, offset);
        let apart = length(minus(from_the_tracker, from_the_reference));
        sum_of_squares += apart * apart;
    }
    Ok(Fit {
        turn,
        shift,
        off_by: (sum_of_squares / samples.len() as f64).sqrt(),
    })
}

/// The two devices are held together, so between any two moments they turn around the same
/// line. Each room sees that line in its own directions. The turn between the rooms is the one
/// that brings all the lines of one room onto the lines of the other.
fn turn_between_the_rooms(samples: &[Sample]) -> Result<Turn, NoFit> {
    let mut sums = [[0.0; 3]; 3];
    let mut pairs = 0;
    for (place, earlier) in samples.iter().enumerate() {
        for later in &samples[place + 1..] {
            let in_the_hmd_room = turned_between(earlier.reference.turn, later.reference.turn);
            let in_the_tracker_room = turned_between(earlier.tracker.turn, later.tracker.turn);
            if length(in_the_hmd_room) < SMALLEST_TURN_THAT_HELPS {
                continue;
            }
            pairs += 1;
            for (row, tracker_part) in sums.iter_mut().zip(in_the_tracker_room) {
                for (sum, hmd_part) in row.iter_mut().zip(in_the_hmd_room) {
                    *sum += tracker_part * hmd_part;
                }
            }
        }
    }
    if pairs < FEWEST_SAMPLES {
        return Err(NoFit::TurnedTooLittle);
    }
    Ok(best_turn_for(sums))
}

fn turned_between(earlier: Turn, later: Turn) -> Vector {
    later.after(earlier.backwards()).axis()
}

/// Horn's method from 1987. The sums of the pairs of lines go into a table of 4 by 4 numbers,
/// and the turn that fits best is the direction this table stretches the most. That direction
/// is found by starting with a guess and letting the table stretch it again and again.
fn best_turn_for(s: [[f64; 3]; 3]) -> Turn {
    let table = [
        [
            s[0][0] + s[1][1] + s[2][2],
            s[1][2] - s[2][1],
            s[2][0] - s[0][2],
            s[0][1] - s[1][0],
        ],
        [
            s[1][2] - s[2][1],
            s[0][0] - s[1][1] - s[2][2],
            s[0][1] + s[1][0],
            s[2][0] + s[0][2],
        ],
        [
            s[2][0] - s[0][2],
            s[0][1] + s[1][0],
            -s[0][0] + s[1][1] - s[2][2],
            s[1][2] + s[2][1],
        ],
        [
            s[0][1] - s[1][0],
            s[2][0] + s[0][2],
            s[1][2] + s[2][1],
            -s[0][0] - s[1][1] + s[2][2],
        ],
    ];
    // Adding this to every stretch makes them all positive, so the biggest one wins.
    let mut lift = 0.0;
    for row in table {
        for number in row {
            lift += f64::abs(number);
        }
    }
    let mut guess = [1.0, 0.0, 0.0, 0.0];
    for _ in 0..ROUNDS_OF_GUESSING {
        let mut stretched = [0.0; 4];
        for (part, row) in stretched.iter_mut().zip(table) {
            for (number, guessed) in row.iter().zip(guess) {
                *part += number * guessed;
            }
        }
        let mut long = 0.0;
        for (part, guessed) in stretched.iter_mut().zip(guess) {
            *part += lift * guessed;
            long += *part * *part;
        }
        let long = long.sqrt();
        for (guessed, part) in guess.iter_mut().zip(stretched) {
            *guessed = part / long;
        }
    }
    let [w, x, y, z] = guess;
    Turn { x, y, z, w }.one_long()
}

/// With the turn known, two things are still unknown: the shift between the rooms, and where
/// the tracker sits on the controller. Every sample says
/// `turned tracker place + shift = reference place + reference turn x tracker on the controller`.
/// That is three sums in six unknowns for each sample. The six are solved by least squares.
fn shift_between_the_rooms(samples: &[Sample], turn: Turn) -> Result<(Vector, Vector), NoFit> {
    let mut table = [[0.0; 7]; 6];
    for sample in samples {
        let reference_rows = sample.reference.turn.rows();
        let wanted = minus(sample.reference.at, turn.turn(sample.tracker.at));
        for axis in 0..3 {
            let mut sum = [0.0; 7];
            sum[axis] = 1.0;
            for (number, reference_part) in sum[3..6].iter_mut().zip(reference_rows[axis]) {
                *number = -reference_part;
            }
            sum[6] = wanted[axis];
            add_to_the_table(&mut table, sum);
        }
    }
    let solved = solve(table)?;
    let shift = [solved[0], solved[1], solved[2]];
    let tracker_from_reference = [solved[3], solved[4], solved[5]];
    Ok((shift, tracker_from_reference))
}

/// Least squares: each sum is multiplied by each of its own numbers and added up. The last
/// column holds the right-hand sides.
fn add_to_the_table(table: &mut [[f64; 7]; 6], sum: [f64; 7]) {
    for (row, by) in table.iter_mut().zip(sum) {
        for (number, part) in row.iter_mut().zip(sum) {
            *number += by * part;
        }
    }
}

/// Six sums with six unknowns, solved the school way: clear one unknown after the other.
fn solve(mut table: [[f64; 7]; 6]) -> Result<[f64; 6], NoFit> {
    for unknown in 0..6 {
        let mut biggest = unknown;
        for row in unknown + 1..6 {
            if table[row][unknown].abs() > table[biggest][unknown].abs() {
                biggest = row;
            }
        }
        table.swap(unknown, biggest);
        let by = table[unknown][unknown];
        if by.abs() < TOO_SMALL_TO_DIVIDE_BY {
            return Err(NoFit::TurnedTooLittle);
        }
        for number in &mut table[unknown] {
            *number /= by;
        }
        let cleared_with = table[unknown];
        for (row, numbers) in table.iter_mut().enumerate() {
            if row == unknown {
                continue;
            }
            let times = numbers[unknown];
            for (number, part) in numbers.iter_mut().zip(cleared_with) {
                *number -= times * part;
            }
        }
    }
    let mut solved = [0.0; 6];
    for (answer, row) in solved.iter_mut().zip(table) {
        *answer = row[6];
    }
    Ok(solved)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const TRACKER_ON_THE_CONTROLLER: Vector = [0.02, -0.05, 0.08];

    /// A turn around a tilted line, so nothing lines up by luck.
    pub fn tilted_turn(angle: f64, tilt: f64) -> Turn {
        let half = angle / 2.0;
        Turn {
            x: half.sin() * tilt.sin() * 0.6,
            y: half.sin() * tilt.cos(),
            z: half.sin() * tilt.sin() * 0.8,
            w: half.cos(),
        }
        .one_long()
    }

    /// What a tracker reports when it is held on a controller that is waved around.
    pub fn sample_at(moment: usize, rooms: Turn, shift: Vector, turns_all_ways: bool) -> Sample {
        let time = moment as f64 * 0.37;
        let tilt = match turns_all_ways {
            true => time * 1.3,
            false => 0.0,
        };
        let reference = Place {
            at: [
                time.sin() * 0.3,
                1.2 + (time * 0.7).cos() * 0.2,
                time.cos() * 0.3,
            ],
            turn: tilted_turn(time * 1.9, tilt),
        };
        let tracker_in_the_hmd_room = Place {
            at: plus(reference.at, reference.turn.turn(TRACKER_ON_THE_CONTROLLER)),
            turn: reference.turn.after(tilted_turn(0.8, 0.5)),
        };
        let back = rooms.backwards();
        let tracker = Place {
            at: back.turn(minus(tracker_in_the_hmd_room.at, shift)),
            turn: back.after(tracker_in_the_hmd_room.turn),
        };
        Sample { reference, tracker }
    }

    pub fn samples(rooms: Turn, shift: Vector, turns_all_ways: bool) -> Vec<Sample> {
        let mut samples = Vec::new();
        for moment in 0..60 {
            samples.push(sample_at(moment, rooms, shift, turns_all_ways));
        }
        samples
    }

    #[test]
    fn it_finds_the_turn_and_the_shift_between_the_rooms() {
        let rooms = tilted_turn(2.1, 0.05);
        let shift = [1.5, -0.1, -2.25];

        let found = fit(&samples(rooms, shift, true)).unwrap();

        let a_place = [0.4, 1.0, -0.7];
        let wanted = plus(rooms.turn(a_place), shift);
        let got = plus(found.turn.turn(a_place), found.shift);
        assert!(
            length(minus(wanted, got)) < 1e-6,
            "{got:?} is not {wanted:?}"
        );
        assert!(found.off_by < 1e-6);
    }

    #[test]
    fn rooms_that_already_match_need_no_change() {
        let found = fit(&samples(Turn::NONE, [0.0; 3], true)).unwrap();

        assert!(length(found.shift) < 1e-6);
        assert!(length(found.turn.axis()) < 1e-6);
    }

    #[test]
    fn a_tracker_that_slips_shows_as_a_bad_fit() {
        let mut slipping = samples(tilted_turn(1.0, 0.1), [0.5, 0.0, 0.5], true);
        for (moment, sample) in slipping.iter_mut().enumerate() {
            sample.tracker.at[0] += moment as f64 * 0.004;
        }

        let found = fit(&slipping).unwrap();

        assert!(found.off_by > 0.02);
    }

    #[test]
    fn a_few_samples_are_not_enough() {
        let few = &samples(Turn::NONE, [0.0; 3], true)[..5];

        assert_eq!(fit(few), Err(NoFit::TooFewSamples));
    }

    #[test]
    fn turning_only_one_way_is_not_enough() {
        let flat = samples(tilted_turn(1.0, 0.0), [0.5, 0.0, 0.5], false);

        assert_eq!(fit(&flat), Err(NoFit::TurnedTooLittle));
    }
}
