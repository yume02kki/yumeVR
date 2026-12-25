use yume_common::{ControllerState, Pose, Position, Rotation, TrackerPoses, TrackerRole};

pub const MOST_LETTERS: usize = 80;
const LENGTH_TOLERANCE: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Update {
    pub head: Option<Pose>,
    pub left: Option<Pose>,
    pub right: Option<Pose>,
    pub trackers: TrackerPoses,
    pub left_input: ControllerState,
    pub right_input: ControllerState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Left,
    Right,
    Waist,
    LeftFoot,
    RightFoot,
}

impl Device {
    pub const ALL: [Device; 5] = [
        Device::Left,
        Device::Right,
        Device::Waist,
        Device::LeftFoot,
        Device::RightFoot,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Device::Left => "left",
            Device::Right => "right",
            Device::Waist => "waist",
            Device::LeftFoot => "left_foot",
            Device::RightFoot => "right_foot",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    fn named(name: &str) -> Option<Device> {
        Device::ALL.into_iter().find(|device| device.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Space(Pose),
    Device(Device, Pose),
    Page,
    Line(String),
    Button(String),
    Done,
}

fn pose_words(pose: Option<Pose>) -> String {
    let Some(pose) = pose else {
        return String::from("none");
    };
    let (at, turned) = (pose.position, pose.rotation);
    format!(
        "{:.5} {:.5} {:.5} {:.5} {:.5} {:.5} {:.5}",
        at.x, at.y, at.z, turned.x, turned.y, turned.z, turned.w
    )
}

fn input_words(input: &ControllerState) -> String {
    format!(
        "{:.3} {:.3} {:.3} {:.3} {} {} {} {}",
        input.trigger,
        input.grip,
        input.stick_x,
        input.stick_y,
        input.primary_button as u8,
        input.secondary_button as u8,
        input.menu_button as u8,
        input.stick_click as u8
    )
}

pub fn update_lines(update: &Update, pressed: &[usize]) -> String {
    let trackers = update.trackers;
    let poses = [
        ("head", update.head),
        ("left", update.left),
        ("right", update.right),
        ("waist", trackers.of(TrackerRole::Waist)),
        ("left_foot", trackers.of(TrackerRole::LeftFoot)),
        ("right_foot", trackers.of(TrackerRole::RightFoot)),
    ];
    let mut lines = String::new();
    for (name, pose) in poses {
        lines += &format!("{name} {}\n", pose_words(pose));
    }
    lines += &format!("left_input {}\n", input_words(&update.left_input));
    lines += &format!("right_input {}\n", input_words(&update.right_input));
    for button in pressed {
        lines += &format!("pressed {button}\n");
    }
    lines += "frame\n";
    lines
}

fn pose_from(words: &str) -> Option<Pose> {
    let mut numbers = [0.0; 7];
    let mut given = words.split_whitespace();
    for number in &mut numbers {
        *number = given.next()?.parse::<f32>().ok()?;
        if !number.is_finite() {
            return None;
        }
    }
    if given.next().is_some() {
        return None;
    }
    let [x, y, z, turn_x, turn_y, turn_z, turn_w] = numbers;
    let length = (turn_x * turn_x + turn_y * turn_y + turn_z * turn_z + turn_w * turn_w).sqrt();
    if (length - 1.0).abs() > LENGTH_TOLERANCE {
        return None;
    }
    Some(Pose {
        position: Position { x, y, z },
        rotation: Rotation {
            x: turn_x / length,
            y: turn_y / length,
            z: turn_z / length,
            w: turn_w / length,
        },
    })
}

fn shown_text(rest: &str) -> String {
    rest.trim().chars().take(MOST_LETTERS).collect()
}

pub fn read_line(line: &str) -> Option<Said> {
    let line = line.trim();
    let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
    match first {
        "done" => Some(Said::Done),
        "page" => Some(Said::Page),
        "line" => Some(Said::Line(shown_text(rest))),
        "button" if !rest.trim().is_empty() => Some(Said::Button(shown_text(rest))),
        "space" => Some(Said::Space(pose_from(rest)?)),
        "device" => {
            let (name, numbers) = rest.split_once(' ')?;
            Some(Said::Device(Device::named(name)?, pose_from(numbers)?))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update() -> Update {
        Update {
            head: Some(Pose {
                position: Position {
                    x: 0.0,
                    y: 1.6,
                    z: 0.25,
                },
                rotation: Rotation::NONE,
            }),
            left: None,
            right: None,
            trackers: TrackerPoses::NONE,
            left_input: ControllerState::RELEASED,
            right_input: ControllerState {
                trigger: 1.0,
                stick_click: true,
                ..ControllerState::RELEASED
            },
        }
    }

    #[test]
    fn an_update_is_nine_lines_that_end_with_frame() {
        let text = update_lines(&update(), &[]);
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(lines.len(), 9);
        assert_eq!(
            lines[0],
            "head 0.00000 1.60000 0.25000 0.00000 0.00000 0.00000 1.00000"
        );
        assert_eq!(lines[1], "left none");
        assert_eq!(lines[5], "right_foot none");
        assert_eq!(lines[7], "right_input 1.000 0.000 0.000 0.000 0 0 0 1");
        assert_eq!(lines[8], "frame");
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn pressed_buttons_come_just_before_frame() {
        let text = update_lines(&update(), &[1]);
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(lines[8], "pressed 1");
        assert_eq!(lines[9], "frame");
    }

    #[test]
    fn a_space_line_is_read() {
        let said = read_line("space 1 0 -2.5 0 0 0 1");

        let Some(Said::Space(pose)) = said else {
            panic!("not read as a space line: {said:?}");
        };
        assert_eq!(pose.position.x, 1.0);
        assert_eq!(pose.position.z, -2.5);
        assert_eq!(pose.rotation, Rotation::NONE);
    }

    #[test]
    fn a_device_line_names_its_device() {
        let said = read_line("device left_foot 0 0.1 0 0 0 0 1");

        assert!(matches!(said, Some(Said::Device(Device::LeftFoot, _))));
        assert_eq!(read_line("device head 0 0 0 0 0 0 1"), None);
    }

    #[test]
    fn a_rotation_that_is_a_little_off_is_made_one_long() {
        let Some(Said::Space(pose)) = read_line("space 0 0 0 0 0 0 1.05") else {
            panic!("not read");
        };

        assert_eq!(pose.rotation.w, 1.0);
    }

    #[test]
    fn numbers_that_make_no_sense_are_refused() {
        assert_eq!(read_line("space 0 0 0 0 0 0 0"), None);
        assert_eq!(read_line("space 0 0 0 0 0 0"), None);
        assert_eq!(read_line("space 0 0 0 0 0 0 1 9"), None);
        assert_eq!(read_line("space nan 0 0 0 0 0 1"), None);
        assert_eq!(read_line("space inf 0 0 0 0 0 1"), None);
        assert_eq!(read_line("space a b c d e f g"), None);
    }

    #[test]
    fn page_lines_and_buttons_are_read() {
        assert_eq!(read_line("page"), Some(Said::Page));
        assert_eq!(read_line("done"), Some(Said::Done));
        assert_eq!(
            read_line("line Hold the stick"),
            Some(Said::Line(String::from("Hold the stick")))
        );
        assert_eq!(
            read_line("button Reset"),
            Some(Said::Button(String::from("Reset")))
        );
        assert_eq!(read_line("button"), None);
        assert_eq!(read_line("something else"), None);
    }

    #[test]
    fn long_text_is_cut() {
        let long = format!("line {}", "a".repeat(500));

        let Some(Said::Line(text)) = read_line(&long) else {
            panic!("not read");
        };

        assert_eq!(text.len(), MOST_LETTERS);
    }
}
