use yume_common::Pose;
use yume_net::ClockCheck;

const NANOS_PER_MILLI: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Status {
    pub hmd_connected: bool,
    pub clock_check: Option<ClockCheck>,
    pub head: Option<Pose>,
    pub bad_packets: u64,
}

pub fn status_line(status: &Status) -> String {
    if !status.hmd_connected {
        return String::from("HMD: none");
    }
    let mut line = String::from("HMD: connected");
    if let Some(clock_check) = status.clock_check {
        let round_trip = clock_check.round_trip_nanos as f64 / NANOS_PER_MILLI;
        let clock_difference = clock_check.their_clock_minus_ours_nanos as f64 / NANOS_PER_MILLI;
        line += &format!(" | round trip: {round_trip:.2} ms");
        line += &format!(" | HMD clock is ahead by: {clock_difference:.2} ms");
    }
    match status.head {
        Some(head) => {
            let position = head.position;
            line += &format!(
                " | head: x {:.2} y {:.2} z {:.2}",
                position.x, position.y, position.z
            );
        }
        None => line += " | head: not tracked",
    }
    if status.bad_packets > 0 {
        line += &format!(" | bad packets: {}", status.bad_packets);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_common::{Position, Rotation};

    const CONNECTED: Status = Status {
        hmd_connected: true,
        clock_check: None,
        head: None,
        bad_packets: 0,
    };

    #[test]
    fn no_hmd_is_one_short_line() {
        let status = Status {
            hmd_connected: false,
            ..CONNECTED
        };

        assert_eq!(status_line(&status), "HMD: none");
    }

    #[test]
    fn a_connected_hmd_without_a_pose_yet() {
        assert_eq!(
            status_line(&CONNECTED),
            "HMD: connected | head: not tracked"
        );
    }

    #[test]
    fn the_full_line_shows_delay_clock_and_head() {
        let status = Status {
            clock_check: Some(ClockCheck {
                their_clock_minus_ours_nanos: -2_500_000,
                round_trip_nanos: 1_250_000,
            }),
            head: Some(Pose {
                position: Position {
                    x: 0.1,
                    y: 1.6,
                    z: -0.25,
                },
                rotation: Rotation {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                },
            }),
            ..CONNECTED
        };

        assert_eq!(
            status_line(&status),
            "HMD: connected | round trip: 1.25 ms | HMD clock is ahead by: -2.50 ms | head: x 0.10 y 1.60 z -0.25"
        );
    }

    #[test]
    fn bad_packets_are_shown_only_when_there_are_some() {
        let status = Status {
            bad_packets: 3,
            ..CONNECTED
        };

        assert_eq!(
            status_line(&status),
            "HMD: connected | head: not tracked | bad packets: 3"
        );
    }
}
