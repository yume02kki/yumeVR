//! An example yumeVR plugin. While the right stick is pressed in, the play space follows the right
//! hand, so you can pull yourself through a game. docs/plugins.md explains the lines.

use std::io::{self, BufRead, Write};

type Place = [f32; 3];

const STICK_CLICK_WORD: usize = 8;
const PAGE: &str = "page\nline Press the right stick in and move your hand.\nbutton Reset\ndone";

#[derive(Default)]
struct Mover {
    hand: Option<Place>,
    hand_before: Option<Place>,
    stick_is_pressed: bool,
    moved: Place,
}

fn place_from(numbers: &str) -> Option<Place> {
    let mut place = [0.0; 3];
    let mut words = numbers.split_whitespace();
    for part in &mut place {
        *part = words.next()?.parse().ok()?;
    }
    Some(place)
}

impl Mover {
    fn hear(&mut self, line: &str) -> Option<String> {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        match first {
            "right" => self.hand = place_from(rest),
            "right_input" => {
                let stick_click = rest.split_whitespace().nth(STICK_CLICK_WORD - 1);
                self.stick_is_pressed = stick_click == Some("1");
            }
            "pressed" => self.moved = [0.0; 3],
            "frame" => return Some(self.answer()),
            _ => {}
        }
        None
    }

    fn answer(&mut self) -> String {
        let held_at = match self.stick_is_pressed {
            true => self.hand,
            false => None,
        };
        if let (Some(now), Some(before)) = (held_at, self.hand_before) {
            for axis in 0..3 {
                self.moved[axis] -= now[axis] - before[axis];
            }
        }
        self.hand_before = held_at;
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

    const STICK_PRESSED: &str = "right_input 0 0 0 0 0 0 0 1";
    const STICK_RELEASED: &str = "right_input 0 0 0 0 0 0 0 0";

    fn frame_with_hand_at(mover: &mut Mover, x: f32, stick: &str) -> String {
        mover.hear(&format!("right {x} 1 0 0 0 0 1"));
        mover.hear(stick);
        let answer = mover.hear("frame").unwrap();
        String::from(answer.lines().next().unwrap())
    }

    #[test]
    fn nothing_moves_while_the_stick_is_not_pressed() {
        let mut mover = Mover::default();

        frame_with_hand_at(&mut mover, 0.0, STICK_RELEASED);
        let space = frame_with_hand_at(&mut mover, 0.5, STICK_RELEASED);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn the_space_goes_the_other_way_as_the_hand_so_the_hand_stays_put_in_the_game() {
        let mut mover = Mover::default();

        frame_with_hand_at(&mut mover, 0.0, STICK_PRESSED);
        let space = frame_with_hand_at(&mut mover, 0.5, STICK_PRESSED);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn letting_go_keeps_the_space_where_it_was_dragged() {
        let mut mover = Mover::default();
        frame_with_hand_at(&mut mover, 0.0, STICK_PRESSED);
        frame_with_hand_at(&mut mover, 0.5, STICK_PRESSED);

        frame_with_hand_at(&mut mover, 2.0, STICK_RELEASED);
        let space = frame_with_hand_at(&mut mover, 2.0, STICK_PRESSED);

        assert_eq!(space, "space -0.5 0 0 0 0 0 1");
    }

    #[test]
    fn a_hand_that_is_not_tracked_does_not_drag() {
        let mut mover = Mover::default();
        frame_with_hand_at(&mut mover, 0.0, STICK_PRESSED);

        mover.hear("right none");
        mover.hear("frame");
        let space = frame_with_hand_at(&mut mover, 3.0, STICK_PRESSED);

        assert_eq!(space, "space 0 0 0 0 0 0 1");
    }

    #[test]
    fn the_reset_button_puts_the_space_back() {
        let mut mover = Mover::default();
        frame_with_hand_at(&mut mover, 0.0, STICK_PRESSED);
        frame_with_hand_at(&mut mover, 0.5, STICK_PRESSED);

        mover.hear("pressed 0");
        let space = frame_with_hand_at(&mut mover, 0.5, STICK_PRESSED);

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
