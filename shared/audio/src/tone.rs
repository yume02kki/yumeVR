use crate::codec::{Channels, SAMPLE_RATE, SAMPLES_PER_PIECE};
use std::f32::consts::TAU;

const TONE_HEIGHT: f32 = 8_000.0;

pub fn tone_piece(channels: Channels, hertz: f32, piece_number: u64) -> Vec<i16> {
    let mut piece = Vec::new();
    let first_sample = piece_number * SAMPLES_PER_PIECE as u64;
    for sample_number in 0..SAMPLES_PER_PIECE as u64 {
        let seconds = (first_sample + sample_number) as f32 / SAMPLE_RATE as f32;
        let turns = (seconds * hertz).fract();
        let sample = ((turns * TAU).sin() * TONE_HEIGHT) as i16;
        for _ in 0..channels.count() {
            piece.push(sample);
        }
    }
    piece
}

pub fn loudness(sound: &[i16]) -> f32 {
    if sound.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for sample in sound {
        sum += (*sample as f32) * (*sample as f32);
    }
    (sum / sound.len() as f32).sqrt()
}

pub fn pitch(sound: &[i16], channels: Channels) -> f32 {
    let count = channels.count();
    let samples = sound.len() / count;
    if samples < 2 {
        return 0.0;
    }
    let mut upward_crossings = 0;
    for sample_number in 1..samples {
        let before = sound[(sample_number - 1) * count];
        let now = sound[sample_number * count];
        if before < 0 && now >= 0 {
            upward_crossings += 1;
        }
    }
    upward_crossings as f32 * SAMPLE_RATE as f32 / samples as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_second(channels: Channels, hertz: f32) -> Vec<i16> {
        let mut sound = Vec::new();
        for piece_number in 0..100 {
            sound.extend(tone_piece(channels, hertz, piece_number));
        }
        sound
    }

    #[test]
    fn a_piece_is_ten_milliseconds_long() {
        assert_eq!(tone_piece(Channels::Mono, 440.0, 0).len(), 480);
        assert_eq!(tone_piece(Channels::Stereo, 440.0, 0).len(), 960);
    }

    #[test]
    fn both_stereo_sides_carry_the_tone() {
        let piece = tone_piece(Channels::Stereo, 440.0, 3);

        for pair in 0..SAMPLES_PER_PIECE {
            assert_eq!(piece[pair * 2], piece[pair * 2 + 1]);
        }
    }

    #[test]
    fn the_pitch_of_a_tone_is_found() {
        let mono = one_second(Channels::Mono, 440.0);
        let stereo = one_second(Channels::Stereo, 1_000.0);

        assert!((pitch(&mono, Channels::Mono) - 440.0).abs() < 2.0);
        assert!((pitch(&stereo, Channels::Stereo) - 1_000.0).abs() < 2.0);
    }

    #[test]
    fn silence_has_no_loudness_and_no_pitch() {
        let silence = vec![0; 4_800];

        assert_eq!(loudness(&silence), 0.0);
        assert_eq!(pitch(&silence, Channels::Mono), 0.0);
        assert_eq!(loudness(&[]), 0.0);
    }

    #[test]
    fn a_tone_is_about_as_loud_as_its_height_says() {
        let sound = one_second(Channels::Mono, 440.0);

        let expected = TONE_HEIGHT / 2.0f32.sqrt();
        assert!((loudness(&sound) - expected).abs() < 50.0);
    }
}
