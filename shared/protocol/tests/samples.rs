use yume_common::{ControllerState, Pose, Position, Rotation};
use yume_protocol::{
    Assembler, Bye, Config, Controller, Fov, Hello, Message, Pong, PoseMessage, Ready, Received,
    Vibration, VideoFormat, VideoFrame, split_into_packets,
};

const COUNTER: u32 = 7;
const TIMESTAMP_NANOS: u64 = 1_000_000;

const NOT_TURNED: Rotation = Rotation {
    x: 0.0,
    y: 0.0,
    z: 0.0,
    w: 1.0,
};

const HEAD_POSE: Pose = Pose {
    position: Position {
        x: 0.0,
        y: 1.6,
        z: 0.0,
    },
    rotation: NOT_TURNED,
};

const RIGHT_CONTROLLER_POSE: Pose = Pose {
    position: Position {
        x: 0.2,
        y: 1.2,
        z: -0.3,
    },
    rotation: NOT_TURNED,
};

fn assert_matches_saved_packet(message: Message, saved_packet: &[u8]) {
    let packets = split_into_packets(&message, COUNTER, TIMESTAMP_NANOS).unwrap();
    assert_eq!(packets, [saved_packet.to_vec()]);

    let received = Assembler::new().add_packet(saved_packet);
    let expected = Received {
        counter: COUNTER,
        timestamp_nanos: TIMESTAMP_NANOS,
        message,
    };
    assert_eq!(received, Ok(Some(expected)));
}

#[test]
fn hello_matches_its_saved_packet() {
    let hello = Hello {
        eye_width: 1832,
        eye_height: 1920,
        left_eye_fov: Fov {
            left: -0.9,
            right: 0.8,
            up: 0.85,
            down: -0.95,
        },
        right_eye_fov: Fov {
            left: -0.8,
            right: 0.9,
            up: 0.85,
            down: -0.95,
        },
        eye_distance: 0.063,
        refresh_rates: vec![72, 90, 120],
        video_formats: vec![VideoFormat::H264],
    };

    assert_matches_saved_packet(
        Message::Hello(hello),
        include_bytes!("../samples/hello.bin"),
    );
}

#[test]
fn config_matches_its_saved_packet() {
    let config = Config {
        width: 3664,
        height: 1920,
        refresh_rate: 90,
        video_format: VideoFormat::H264,
        pc_udp_port: 9944,
    };

    assert_matches_saved_packet(
        Message::Config(config),
        include_bytes!("../samples/config.bin"),
    );
}

#[test]
fn ready_matches_its_saved_packet() {
    let ready = Ready { hmd_udp_port: 9945 };

    assert_matches_saved_packet(
        Message::Ready(ready),
        include_bytes!("../samples/ready.bin"),
    );
}

#[test]
fn bye_matches_its_saved_packet() {
    let bye = Bye { reason: 0 };

    assert_matches_saved_packet(Message::Bye(bye), include_bytes!("../samples/bye.bin"));
}

#[test]
fn ping_matches_its_saved_packet() {
    assert_matches_saved_packet(Message::Ping, include_bytes!("../samples/ping.bin"));
}

#[test]
fn pong_matches_its_saved_packet() {
    let pong = Pong {
        ping_sent_nanos: 111,
        ping_arrived_nanos: 222,
    };

    assert_matches_saved_packet(Message::Pong(pong), include_bytes!("../samples/pong.bin"));
}

#[test]
fn pose_matches_its_saved_packet() {
    let left_input = ControllerState {
        primary_button: true,
        stick_click: true,
        trigger: 1.0,
        grip: 0.5,
        stick_x: -0.25,
        stick_y: 0.75,
        ..ControllerState::RELEASED
    };
    let pose = PoseMessage {
        left_input,
        right_input: ControllerState::RELEASED,
        head: Some(HEAD_POSE),
        left_controller: None,
        right_controller: Some(RIGHT_CONTROLLER_POSE),
    };

    assert_matches_saved_packet(Message::Pose(pose), include_bytes!("../samples/pose.bin"));
}

#[test]
fn video_frame_matches_its_saved_packet() {
    let frame = VideoFrame {
        number: 7,
        head_pose: HEAD_POSE,
        h264: vec![0, 0, 0, 1, 103, 66, 0, 31],
    };

    assert_matches_saved_packet(
        Message::VideoFrame(frame),
        include_bytes!("../samples/video_frame.bin"),
    );
}

#[test]
fn vibration_matches_its_saved_packet() {
    let vibration = Vibration {
        controller: Controller::Right,
        strength: 0.5,
        length_millis: 300,
    };

    assert_matches_saved_packet(
        Message::Vibration(vibration),
        include_bytes!("../samples/vibration.bin"),
    );
}

#[test]
fn game_sound_matches_its_saved_packet() {
    let sound = Message::GameSound {
        opus: vec![1, 2, 3, 4],
    };

    assert_matches_saved_packet(sound, include_bytes!("../samples/game_sound.bin"));
}

#[test]
fn mic_sound_matches_its_saved_packet() {
    let sound = Message::MicSound {
        opus: vec![5, 6, 7],
    };

    assert_matches_saved_packet(sound, include_bytes!("../samples/mic_sound.bin"));
}
