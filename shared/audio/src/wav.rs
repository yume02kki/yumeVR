use crate::AudioError;
use crate::codec::{Channels, SAMPLE_RATE};

const HEADER_LENGTH: usize = 44;
const PLAIN_SAMPLES: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub channels: Channels,
    pub samples: Vec<i16>,
}

pub fn write_wav(sound: &Sound) -> Vec<u8> {
    let channel_count = sound.channels.count() as u16;
    let data_length = (sound.samples.len() * 2) as u32;
    let bytes_per_frame = channel_count * BITS_PER_SAMPLE / 8;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(data_length + HEADER_LENGTH as u32 - 8).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&PLAIN_SAMPLES.to_le_bytes());
    bytes.extend_from_slice(&channel_count.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * bytes_per_frame as u32).to_le_bytes());
    bytes.extend_from_slice(&bytes_per_frame.to_le_bytes());
    bytes.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_length.to_le_bytes());
    for sample in &sound.samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

pub fn read_wav(bytes: &[u8]) -> Result<Sound, AudioError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("it is not a WAV file"));
    }
    let mut channels = None;
    let mut place = 12;
    while place + 8 <= bytes.len() {
        let name = &bytes[place..place + 4];
        let length = u32_at(bytes, place + 4) as usize;
        let start = place + 8;
        let end = (start + length).min(bytes.len());
        if name == b"fmt " {
            channels = Some(channels_from(&bytes[start..end])?);
        }
        if name == b"data" {
            let Some(channels) = channels else {
                return Err(bad("the sound comes before its description"));
            };
            return Ok(Sound {
                channels,
                samples: samples_from(&bytes[start..end]),
            });
        }
        place = end + length % 2;
    }
    Err(bad("there is no sound in it"))
}

fn channels_from(format: &[u8]) -> Result<Channels, AudioError> {
    if format.len() < 16 {
        return Err(bad("its description is cut short"));
    }
    let kind = u16_at(format, 0);
    let channel_count = u16_at(format, 2);
    let rate = u32_at(format, 4);
    let bits = u16_at(format, 14);
    if kind != PLAIN_SAMPLES || bits != BITS_PER_SAMPLE {
        return Err(bad("only plain 16-bit sound is read"));
    }
    if rate != SAMPLE_RATE {
        return Err(bad("only 48,000 samples a second is read"));
    }
    match channel_count {
        1 => Ok(Channels::Mono),
        2 => Ok(Channels::Stereo),
        _ => Err(bad("only mono and stereo are read")),
    }
}

fn samples_from(data: &[u8]) -> Vec<i16> {
    let mut samples = Vec::new();
    let mut place = 0;
    while place + 2 <= data.len() {
        samples.push(i16::from_le_bytes([data[place], data[place + 1]]));
        place += 2;
    }
    samples
}

fn u16_at(bytes: &[u8], place: usize) -> u16 {
    u16::from_le_bytes([bytes[place], bytes[place + 1]])
}

fn u32_at(bytes: &[u8], place: usize) -> u32 {
    let mut number = [0; 4];
    number.copy_from_slice(&bytes[place..place + 4]);
    u32::from_le_bytes(number)
}

fn bad(why: &str) -> AudioError {
    AudioError::BadSoundFile(String::from(why))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_sound(channels: Channels) -> Sound {
        Sound {
            channels,
            samples: vec![0, 1, -1, 32_767, -32_768, 12],
        }
    }

    #[test]
    fn a_written_file_reads_back_the_same() {
        for channels in [Channels::Mono, Channels::Stereo] {
            let sound = short_sound(channels);

            assert_eq!(read_wav(&write_wav(&sound)), Ok(sound));
        }
    }

    #[test]
    fn the_header_is_44_bytes_and_says_how_long_the_sound_is() {
        let bytes = write_wav(&short_sound(Channels::Stereo));

        assert_eq!(bytes.len(), 44 + 12);
        assert_eq!(u32_at(&bytes, 40), 12);
        assert_eq!(u32_at(&bytes, 4), 44 + 12 - 8);
    }

    #[test]
    fn extra_parts_before_the_sound_are_skipped() {
        let written = write_wav(&short_sound(Channels::Mono));
        let mut bytes = written[..36].to_vec();
        bytes.extend_from_slice(b"LIST");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&[1, 2, 3, 0]);
        bytes.extend_from_slice(&written[36..]);

        assert_eq!(read_wav(&bytes), Ok(short_sound(Channels::Mono)));
    }

    #[test]
    fn a_file_at_another_speed_is_refused() {
        let mut bytes = write_wav(&short_sound(Channels::Mono));
        bytes[24..28].copy_from_slice(&44_100u32.to_le_bytes());

        assert!(matches!(read_wav(&bytes), Err(AudioError::BadSoundFile(_))));
    }

    #[test]
    fn something_that_is_not_a_wav_file_is_refused() {
        assert!(read_wav(b"hello").is_err());
        assert!(read_wav(b"RIFF0000WAVE").is_err());
    }
}
