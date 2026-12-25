//! An example yumeVR plugin. Hold Y or B and that hand grabs the world: move the hand and the play
//! space follows, so you can pull yourself through a game. docs/plugins.md explains the lines.

use std::io::{self, BufRead, Write};

type Place = [f32; 3];

const SECONDARY_BUTTON_WORD: usize = 6;
const STICK_CLICK_WORD: usize = 8;
/// A short press is for the game. The HMD reports about 90 times a second, so this is a third
/// of a second.
const FRAMES_TO_HOLD: u32 = 30;
const PAGE: &str =
    "page\nline Hold Y or B and move that hand. Click the left stick to reset.\nbutton Reset\ndone";

#[derive(Default)]
struct Mover {
    left: Hand,
    right: Hand,
    left_stick_is_clicked: bool,
    moved: Place,
}

#[derive(Default)]
struct Hand {
    place: Option<Place>,
    /// Where the hand was one frame ago, while it grabs the world.
    grabbed_at: Option<Place>,
    button_is_held: bool,
    frames_held: u32,
}

fn place_from(numbers: &str) -> Option<Place> {
    let mut place = [0.0; 3];
    let mut words = numbers.split_whitespace();
    for part in &mut place {
        *part = words.next()?.parse().ok()?;
    }
    Some(place)
}

fn is_pressed(input: &str, word: usize) -> bool {
    input.split_whitespace().nth(word - 1) == Some("1")
}

impl Hand {
    /// How far the hand moved since the last frame while it grabs the world.
    fn pull(&mut self) -> Option<Place> {
        self.frames_held = match self.button_is_held {
            true => self.frames_held.saturating_add(1),
            false => 0,
        };
        let now = match self.frames_held >= FRAMES_TO_HOLD {
            true => self.place,
            false => None,
        };
        let before = std::mem::replace(&mut self.grabbed_at, now);
        let (now, before) = (now?, before?);
        Some([now[0] - before[0], now[1] - before[1], now[2] - before[2]])
    }

    fn let_go(&mut self) {
        self.grabbed_at = None;
    }
}

impl Mover {
    fn hear(&mut self, line: &str) -> Option<String> {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        match first {
            "left" => self.left.place = place_from(rest),
            "right" => self.right.place = place_from(rest),
            "left_input" => {
                self.left.button_is_held = is_pressed(rest, SECONDARY_BUTTON_WORD);
                self.left_stick_is_clicked = is_pressed(rest, STICK_CLICK_WORD);
            }
            "right_input" => self.right.button_is_held = is_pressed(rest, SECONDARY_BUTTON_WORD),
            "pressed" => self.moved = [0.0; 3],
            "frame" => return Some(self.answer()),
            _ => {}
        }
        None
    }

    fn answer(&mut self) -> String {
        // When both hands grab, the one that grabbed last leads, so they never pull against
        // each other.
        let left_pull = self.left.pull();
        let right_pull = self.right.pull();
        let pull = match self.left.frames_held <= self.right.frames_held {
            true => left_pull.or(right_pull),
            false => right_pull.or(left_pull),
        };
        if let Some(pull) = pull {
            for (moved, pulled) in self.moved.iter_mut().zip(pull) {
                *moved -= pulled;
            }
        }
        if self.left_stick_is_clicked {
            self.moved = [0.0; 3];
            self.left.let_go();
            self.right.let_go();
        }
        let [x, y, z] = self.moved;
        format!("space {x} {y} {z} 0 0 0 1\n{PAGE}")
    }
}

fn main() {
    let mut mover = Mover::default();
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else {
            return;
        };
        let Some(answer) = mover.hear(&line) else {
            continue;
        };
        if writeln!(output, "{answer}").is_err() || output.flush().is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: &str = "0 0 0 0 0 1 0 0";
    const RELEASED: &str = "0 0 0 0 0 0 0 0";
    const STICK_CLICKED: &str = "0 0 0 0 0 0 0 1";

    fn frame(mover: &mut Mover, hand: &str, x: f32, input: &str) -> String {
        mover.hear(&format!("{hand} {x} 1 0 0 0 0 1"));
        mover.hear(&format!("{hand}_input {input}"));
        let answer = mover.hear("frame").unwrap();
        String::from(answer.lines().next().unwrap())
    }

    fn hold_long_enough(mover: &mut Mover, hand: &str, x: f32) {
        for _ in 0..FRAMES_TO_HOLD {
            frame(mover, hand, x, HELD);
        }
    }

    #[test]
    fn nothing_moves_while_no_button_is_held() {
        let mut mover = Mover::default();

        frame(&mut mover, "right", 0.0, RELEASED);
        let space = frame(&mut mover, "right", 0.5, RELEASED);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn a_short_press_is_left_to_the_game() {
        let mut mover = Mover::default();

        frame(&mut mover, "right", 0.0, HELD);
        let space = frame(&mut mover, "right", 0.5, HELD);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn after_a_long_hold_of_b_the_space_follows_the_right_hand() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);

        let space = frame(&mut mover, "right", 0.5, HELD);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn after_a_long_hold_of_y_the_space_follows_the_left_hand() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "left", 0.0);

        let space = frame(&mut mover, "left", 0.25, HELD);

        assert_eq!(space, "space -0.25 0 0 0 0 0 1");
    }

    #[test]
    fn when_both_hands_grab_the_one_that_grabbed_last_leads() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "left", 0.0);
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.0, HELD);

        mover.hear("left 0.5 1 0 0 0 0 1");
        let space = frame(&mut mover, "right", 0.25, HELD);

        assert_eq!(space, "space -0.25 0 0 0 0 0 1");
    }

    #[test]
    fn when_the_last_hand_lets_go_the_other_one_leads_again() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "left", 0.0);
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.0, RELEASED);

        let space = frame(&mut mover, "left", 0.5, HELD);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn letting_go_keeps_the_space_where_it_was_dragged() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.5, HELD);

        frame(&mut mover, "right", 2.0, RELEASED);
        hold_long_enough(&mut mover, "right", 2.0);
        let space = frame(&mut mover, "right", 2.0, HELD);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn a_hand_that_is_not_tracked_does_not_drag() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);

        mover.hear("right none");
        mover.hear("frame");
        let space = frame(&mut mover, "right", 3.0, HELD);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn clicking_the_left_stick_puts_the_space_back() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.5, HELD);

        let space = frame(&mut mover, "left", 0.0, STICK_CLICKED);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn clicking_the_right_stick_resets_nothing() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.5, HELD);

        let space = frame(&mut mover, "right", 0.5, STICK_CLICKED);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn the_reset_button_puts_the_space_back() {
        let mut mover = Mover::default();
        hold_long_enough(&mut mover, "right", 0.0);
        frame(&mut mover, "right", 0.5, HELD);

        mover.hear("pressed 0");
        let space = frame(&mut mover, "right", 0.5, HELD);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn every_answer_ends_with_done_and_shows_its_page() {
        let mut mover = Mover::default();

        let answer = mover.hear("frame").unwrap();

        assert!(answer.contains("\nbutton Reset\n"));
        assert!(answer.ends_with("done"));
    }
}
