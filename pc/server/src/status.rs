use crate::quality::QualityReason;
use crate::sound::SoundStatus;
use crate::video_stream::VideoStatus;
use yume_common::Pose;
use yume_net::ClockCheck;

const NANOS_PER_MILLI: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Status {
    pub hmd_connected: bool,
    pub clock_check: Option<ClockCheck>,
    pub head: Option<Pose>,
    pub bad_packets: u64,
    pub video: VideoStatus,
    pub sound: SoundStatus,
}

pub fn status_line(status: &Status) -> String {
    if !status.hmd_connected {
        return String::from("HMD: none");
    }
    let mut line = String::from("HMD: connected");
    if let Some(clock_check) = status.clock_check {
        let round_trip = millis(clock_check.round_trip_nanos);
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
    line += &video_part(&status.video);
    line += &sound_part(&status.sound);
    if status.bad_packets > 0 {
        line += &format!(" | bad packets: {}", status.bad_packets);
    }
    line
}

fn video_part(video: &VideoStatus) -> String {
    let why = match video.quality.reason {
        QualityReason::NothingWasLost => "nothing was lost",
        QualityReason::FramesWereLost => "frames were lost",
        QualityReason::ComingBack => "coming back",
    };
    format!(
        " | frames sent: {} | draw: {:.2} ms, encode: {:.2} ms, send: {:.2} ms | quality: {}%, {why}",
        video.frames_sent,
        millis(video.draw_nanos),
        millis(video.encode_nanos),
        millis(video.send_nanos),
        video.quality.percent,
    )
}

fn sound_part(sound: &SoundStatus) -> String {
    format!(
        " | sound sent: {} | mic received: {}, gaps covered: {}",
        sound.game_pieces_sent, sound.mic_pieces_received, sound.mic_gaps_covered,
    )
}

fn millis(nanos: u64) -> f64 {
    nanos as f64 / NANOS_PER_MILLI
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::Quality;
    use yume_common::{Position, Rotation};

    const NO_VIDEO_YET: &str = " | frames sent: 0 | draw: 0.00 ms, encode: 0.00 ms, send: 0.00 ms | quality: 100%, nothing was lost | sound sent: 0 | mic received: 0, gaps covered: 0";

    const CONNECTED: Status = Status {
        hmd_connected: true,
        clock_check: None,
        head: None,
        bad_packets: 0,
        video: VideoStatus {
            frames_sent: 0,
            draw_nanos: 0,
            encode_nanos: 0,
            send_nanos: 0,
            quality: Quality::FULL,
        },
        sound: SoundStatus {
            game_pieces_sent: 0,
            mic_pieces_received: 0,
            mic_gaps_covered: 0,
        },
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
            format!("HMD: connected | head: not tracked{NO_VIDEO_YET}")
        );
    }

    #[test]
    fn the_line_shows_delay_clock_and_head() {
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
            format!(
                "HMD: connected | round trip: 1.25 ms | HMD clock is ahead by: -2.50 ms | head: x 0.10 y 1.60 z -0.25{NO_VIDEO_YET}"
            )
        );
    }

    #[test]
    fn the_line_shows_the_time_spent_in_each_video_step() {
        let status = Status {
            video: VideoStatus {
                frames_sent: 180,
                draw_nanos: 1_500_000,
                encode_nanos: 3_250_000,
                send_nanos: 40_000,
                quality: Quality::FULL,
            },
            ..CONNECTED
        };

        assert_eq!(
            status_line(&status),
            "HMD: connected | head: not tracked | frames sent: 180 | draw: 1.50 ms, encode: 3.25 ms, send: 0.04 ms | quality: 100%, nothing was lost | sound sent: 0 | mic received: 0, gaps covered: 0"
        );
    }

    #[test]
    fn the_line_counts_sound_and_mic_pieces() {
        let status = Status {
            sound: SoundStatus {
                game_pieces_sent: 300,
                mic_pieces_received: 280,
                mic_gaps_covered: 4,
            },
            ..CONNECTED
        };

        assert!(
            status_line(&status)
                .ends_with(" | sound sent: 300 | mic received: 280, gaps covered: 4")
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
            format!("HMD: connected | head: not tracked{NO_VIDEO_YET} | bad packets: 3")
        );
    }
}
