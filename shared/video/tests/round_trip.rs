use yume_video::{Decoder, Encoder, EncoderSettings, Picture};

const WIDTH: usize = 320;
const HEIGHT: usize = 240;

const SETTINGS: EncoderSettings = EncoderSettings {
    bits_per_second: 2_000_000,
    frames_per_second: 90.0,
    frames_between_keyframes: 90,
};

fn moving_gradient(frame_number: usize) -> Picture {
    let mut rgb = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let shifted_x = (x + frame_number * 4) % WIDTH;
            rgb.push((shifted_x * 255 / WIDTH) as u8);
            rgb.push((y * 255 / HEIGHT) as u8);
            rgb.push(128);
        }
    }
    Picture::new(WIDTH, HEIGHT, rgb).unwrap()
}

#[test]
fn a_rebuilt_picture_is_close_to_the_original() {
    let mut encoder = Encoder::new(SETTINGS).unwrap();
    let mut decoder = Decoder::new().unwrap();

    for frame_number in 0..10 {
        let original = moving_gradient(frame_number);
        let frame = encoder.encode(&original).unwrap();
        let rebuilt = decoder.decode(&frame.h264).unwrap().unwrap();

        let difference = original.average_difference(&rebuilt).unwrap();
        assert!(
            difference < 4.0,
            "frame {frame_number} differs by {difference}"
        );
    }
}

#[test]
fn every_picture_gives_a_frame_straight_away() {
    let mut encoder = Encoder::new(SETTINGS).unwrap();
    let mut decoder = Decoder::new().unwrap();

    for frame_number in 0..30 {
        let frame = encoder.encode(&moving_gradient(frame_number)).unwrap();

        assert!(!frame.h264.is_empty());
        assert!(decoder.decode(&frame.h264).unwrap().is_some());
    }
}

#[test]
fn the_first_frame_is_a_keyframe_and_the_next_is_not() {
    let mut encoder = Encoder::new(SETTINGS).unwrap();

    assert!(encoder.encode(&moving_gradient(0)).unwrap().is_keyframe);
    assert!(!encoder.encode(&moving_gradient(1)).unwrap().is_keyframe);
}

#[test]
fn a_keyframe_can_be_requested() {
    let mut encoder = Encoder::new(SETTINGS).unwrap();
    encoder.encode(&moving_gradient(0)).unwrap();
    encoder.encode(&moving_gradient(1)).unwrap();

    encoder.request_keyframe();

    assert!(encoder.encode(&moving_gradient(2)).unwrap().is_keyframe);
    assert!(!encoder.encode(&moving_gradient(3)).unwrap().is_keyframe);
}

#[test]
fn a_decoder_that_missed_the_start_can_begin_at_a_keyframe() {
    let mut encoder = Encoder::new(SETTINGS).unwrap();
    encoder.encode(&moving_gradient(0)).unwrap();
    encoder.encode(&moving_gradient(1)).unwrap();
    encoder.request_keyframe();
    let original = moving_gradient(2);
    let keyframe = encoder.encode(&original).unwrap();

    let mut late_decoder = Decoder::new().unwrap();
    let rebuilt = late_decoder.decode(&keyframe.h264).unwrap().unwrap();

    assert!(original.average_difference(&rebuilt).unwrap() < 4.0);
}

#[test]
fn a_keyframe_comes_by_itself_after_the_set_number_of_frames() {
    let settings = EncoderSettings {
        frames_between_keyframes: 5,
        ..SETTINGS
    };
    let mut encoder = Encoder::new(settings).unwrap();
    let mut keyframes = Vec::new();

    for frame_number in 0..11 {
        if encoder
            .encode(&moving_gradient(frame_number))
            .unwrap()
            .is_keyframe
        {
            keyframes.push(frame_number);
        }
    }

    assert_eq!(keyframes, [0, 5, 10]);
}

#[test]
fn rubbish_is_an_error_or_no_picture_but_never_a_crash() {
    let mut decoder = Decoder::new().unwrap();

    let result = decoder.decode(&[1, 2, 3, 4, 5, 6, 7, 8]);

    assert!(!matches!(result, Ok(Some(_))));
}
