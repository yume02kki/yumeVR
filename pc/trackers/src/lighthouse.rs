use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};
use yume_common::{Pose, Position, Rotation, TRACKER_COUNT, TrackerPoses, TrackerRole};

/// A tracker that said nothing for this long is out of sight, or off.
const LOST_AFTER: Duration = Duration::from_secs(1);
const NUMBERS_IN_A_POSE: usize = 7;
/// libsurvive's own argument. With it, it asks every free dongle once a second to pair.
const PAIR_WITH_FREE_DONGLES: &str = "--pair-device";

pub struct Lighthouse {
    program: Child,
    lines: Receiver<String>,
    /// Which tracker, by its serial number, is worn where.
    roles: Vec<(String, TrackerRole)>,
    newest: [Option<(Pose, Instant)>; TRACKER_COUNT],
}

impl Lighthouse {
    /// With `pairs`, every dongle that has no tracker yet takes the first tracker that asks.
    pub fn start(program: &Path, roles_file: &Path, pairs: bool) -> io::Result<Lighthouse> {
        let mut command = Command::new(program);
        if pairs {
            command.arg(PAIR_WITH_FREE_DONGLES);
        }
        // The program ends when its input closes, and that happens when we are gone.
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut program = command.spawn()?;
        let Some(output) = program.stdout.take() else {
            let _ = program.kill();
            let _ = program.wait();
            return Err(io::Error::other("yume-lighthouse has no pipe"));
        };
        let (heard, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else {
                    break;
                };
                if heard.send(line).is_err() {
                    break;
                }
            }
        });
        let roles_text = std::fs::read_to_string(roles_file).unwrap_or_default();
        Ok(Lighthouse {
            program,
            lines,
            roles: roles_from(&roles_text),
            newest: [None; TRACKER_COUNT],
        })
    }

    pub fn listen(&mut self) {
        while let Ok(line) = self.lines.try_recv() {
            let Some((serial, pose)) = tracker_from(&line) else {
                continue;
            };
            if let Some(role) = self.role_of(&serial) {
                self.newest[place_of(role)] = Some((pose, Instant::now()));
            }
        }
    }

    pub fn poses(&self) -> TrackerPoses {
        let mut poses = TrackerPoses::NONE;
        for role in TrackerRole::ALL {
            if let Some((pose, heard)) = self.newest[place_of(role)]
                && heard.elapsed() < LOST_AFTER
            {
                poses.set(role, Some(pose));
            }
        }
        poses
    }

    /// A tracker that the roles file does not name gets the first role that is still free.
    fn role_of(&mut self, serial: &str) -> Option<TrackerRole> {
        if let Some((_, role)) = self.roles.iter().find(|(known, _)| known == serial) {
            return Some(*role);
        }
        let role = first_free_role(&self.roles)?;
        println!("tracker {serial} is the {}", name_of(role));
        self.roles.push((String::from(serial), role));
        Some(role)
    }
}

impl Drop for Lighthouse {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

fn place_of(role: TrackerRole) -> usize {
    TrackerRole::ALL
        .iter()
        .position(|known| *known == role)
        .unwrap_or(0)
}

fn name_of(role: TrackerRole) -> &'static str {
    match role {
        TrackerRole::Waist => "waist",
        TrackerRole::LeftFoot => "left_foot",
        TrackerRole::RightFoot => "right_foot",
    }
}

fn first_free_role(roles: &[(String, TrackerRole)]) -> Option<TrackerRole> {
    TrackerRole::ALL
        .into_iter()
        .find(|role| roles.iter().all(|(_, taken)| taken != role))
}

/// Each line of the file is a serial number and a role, such as "LHR-1A2B3C4D waist".
fn roles_from(text: &str) -> Vec<(String, TrackerRole)> {
    let mut roles = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(serial), Some(role)) = (words.next(), words.next()) else {
            continue;
        };
        let role = TrackerRole::ALL
            .into_iter()
            .find(|known| name_of(*known) == role);
        if let Some(role) = role {
            roles.push((String::from(serial), role));
        }
    }
    roles
}

/// A line is "tracker SERIAL x y z" and then the rotation as "x y z w".
fn tracker_from(line: &str) -> Option<(String, Pose)> {
    let mut words = line.split_whitespace();
    if words.next()? != "tracker" {
        return None;
    }
    let serial = words.next()?;
    let mut numbers = [0.0; NUMBERS_IN_A_POSE];
    for number in &mut numbers {
        *number = words.next()?.parse::<f32>().ok()?;
        if !number.is_finite() {
            return None;
        }
    }
    let [x, y, z, turn_x, turn_y, turn_z, turn_w] = numbers;
    let pose = Pose {
        position: Position { x, y, z },
        rotation: Rotation {
            x: turn_x,
            y: turn_y,
            z: turn_z,
            w: turn_w,
        },
    };
    Some((String::from(serial), pose))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tracker_line_gives_its_serial_and_pose() {
        let (serial, pose) = tracker_from("tracker LHR-1 1 2 3 0 0 0 1").unwrap();

        assert_eq!(serial, "LHR-1");
        assert_eq!(pose.position.y, 2.0);
        assert_eq!(pose.rotation.w, 1.0);
    }

    #[test]
    fn other_lines_and_broken_lines_are_skipped() {
        assert!(tracker_from("Info: Loaded drivers").is_none());
        assert!(tracker_from("tracker LHR-1 1 2 3").is_none());
        assert!(tracker_from("tracker LHR-1 1 2 3 0 0 0 nan").is_none());
        assert!(tracker_from("").is_none());
    }

    #[test]
    fn the_roles_file_says_which_tracker_is_worn_where() {
        let roles = roles_from("LHR-A right_foot\nLHR-B waist\nnonsense\nLHR-C hat\n");

        assert_eq!(
            roles,
            vec![
                (String::from("LHR-A"), TrackerRole::RightFoot),
                (String::from("LHR-B"), TrackerRole::Waist),
            ]
        );
    }

    #[test]
    fn free_roles_are_given_out_from_the_waist_down() {
        let mut roles = Vec::new();
        assert_eq!(first_free_role(&roles), Some(TrackerRole::Waist));

        roles.push((String::from("LHR-A"), TrackerRole::Waist));
        roles.push((String::from("LHR-B"), TrackerRole::RightFoot));
        assert_eq!(first_free_role(&roles), Some(TrackerRole::LeftFoot));

        roles.push((String::from("LHR-C"), TrackerRole::LeftFoot));
        assert_eq!(first_free_role(&roles), None);
    }
}
