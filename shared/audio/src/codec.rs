use crate::AudioError;

pub const SAMPLE_RATE: u32 = 48_000;
pub const SAMPLES_PER_PIECE: usize = 480;

const LARGEST_PACKET: usize = 1_275;
const GAME_BITS_PER_SECOND: i32 = 128_000;
const MIC_BITS_PER_SECOND: i32 = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    Mono,
    Stereo,
}

impl Channels {
    pub fn count(self) -> usize {
        match self {
            Channels::Mono => 1,
            Channels::Stereo => 2,
        }
    }

    pub fn piece_length(self) -> usize {
        SAMPLES_PER_PIECE * self.count()
    }

    fn for_opus(self) -> opus::Channels {
        match self {
            Channels::Mono => opus::Channels::Mono,
            Channels::Stereo => opus::Channels::Stereo,
        }
    }
}

pub struct SoundEncoder {
    codec: opus::Encoder,
    channels: Channels,
}

impl SoundEncoder {
    pub fn new(channels: Channels) -> Result<SoundEncoder, AudioError> {
        let (application, bits_per_second) = match channels {
            Channels::Mono => (opus::Application::Voip, MIC_BITS_PER_SECOND),
            Channels::Stereo => (opus::Application::Audio, GAME_BITS_PER_SECOND),
        };
        let mut codec = opus::Encoder::new(SAMPLE_RATE, channels.for_opus(), application)
            .map_err(codec_error)?;
        codec
            .set_bitrate(opus::Bitrate::Bits(bits_per_second))
            .map_err(codec_error)?;
        Ok(SoundEncoder { codec, channels })
    }

    pub fn encode(&mut self, piece: &[i16]) -> Result<Vec<u8>, AudioError> {
        if piece.len() != self.channels.piece_length() {
            return Err(AudioError::WrongPieceLength);
        }
        self.codec
            .encode_vec(piece, LARGEST_PACKET)
            .map_err(codec_error)
    }
}

pub struct SoundDecoder {
    codec: opus::Decoder,
    channels: Channels,
}

impl SoundDecoder {
    pub fn new(channels: Channels) -> Result<SoundDecoder, AudioError> {
        let codec = opus::Decoder::new(SAMPLE_RATE, channels.for_opus()).map_err(codec_error)?;
        Ok(SoundDecoder { codec, channels })
    }

    pub fn decode(&mut self, opus: &[u8]) -> Result<Vec<i16>, AudioError> {
        if opus.is_empty() {
            return Err(AudioError::WrongPieceLength);
        }
        self.decode_or_cover(opus)
    }

    pub fn cover_a_missing_piece(&mut self) -> Result<Vec<i16>, AudioError> {
        self.decode_or_cover(&[])
    }

    fn decode_or_cover(&mut self, opus: &[u8]) -> Result<Vec<i16>, AudioError> {
        let mut piece = vec![0; self.channels.piece_length()];
        let samples = self
            .codec
            .decode(opus, &mut piece, false)
            .map_err(codec_error)?;
        if samples != SAMPLES_PER_PIECE {
            return Err(AudioError::WrongPieceLength);
        }
        Ok(piece)
    }
}

fn codec_error(error: opus::Error) -> AudioError {
    AudioError::Codec(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::{loudness, pitch, tone_piece};

    const PIECES: usize = 50;

    fn round_trip(channels: Channels, hertz: f32) -> Vec<i16> {
        let mut encoder = SoundEncoder::new(channels).unwrap();
        let mut decoder = SoundDecoder::new(channels).unwrap();
        let mut rebuilt = Vec::new();
        for piece_number in 0..PIECES {
            let piece = tone_piece(channels, hertz, piece_number as u64);
            let opus = encoder.encode(&piece).unwrap();
            rebuilt.extend(decoder.decode(&opus).unwrap());
        }
        rebuilt
    }

    fn original(channels: Channels, hertz: f32) -> Vec<i16> {
        let mut sound = Vec::new();
        for piece_number in 0..PIECES {
            sound.extend(tone_piece(channels, hertz, piece_number as u64));
        }
        sound
    }

    fn largest_step(sound: &[i16], channels: Channels) -> i32 {
        let count = channels.count();
        let mut largest = 0;
        for place in count..sound.len() {
            let step = (sound[place] as i32 - sound[place - count] as i32).abs();
            largest = largest.max(step);
        }
        largest
    }

    #[test]
    fn a_stereo_tone_comes_back_close_to_the_original() {
        let rebuilt = round_trip(Channels::Stereo, 440.0);
        let original = original(Channels::Stereo, 440.0);
        let settled = Channels::Stereo.piece_length() * 5;

        let before = loudness(&original[settled..]);
        let after = loudness(&rebuilt[settled..]);
        let heard = pitch(&rebuilt[settled..], Channels::Stereo);

        assert!((after - before).abs() < before * 0.1, "{before} {after}");
        assert!((heard - 440.0).abs() < 5.0, "{heard}");
    }

    #[test]
    fn a_mono_tone_comes_back_close_to_the_original() {
        let rebuilt = round_trip(Channels::Mono, 300.0);
        let original = original(Channels::Mono, 300.0);
        let settled = Channels::Mono.piece_length() * 5;

        let before = loudness(&original[settled..]);
        let after = loudness(&rebuilt[settled..]);
        let heard = pitch(&rebuilt[settled..], Channels::Mono);

        assert!((after - before).abs() < before * 0.15, "{before} {after}");
        assert!((heard - 300.0).abs() < 5.0, "{heard}");
    }

    #[test]
    fn a_compressed_piece_is_much_smaller_than_the_sound() {
        let mut encoder = SoundEncoder::new(Channels::Stereo).unwrap();
        let piece = tone_piece(Channels::Stereo, 440.0, 0);

        let opus = encoder.encode(&piece).unwrap();

        assert!(opus.len() < piece.len() * 2 / 4);
    }

    #[test]
    fn a_piece_of_the_wrong_length_is_refused() {
        let mut encoder = SoundEncoder::new(Channels::Stereo).unwrap();
        let mono_piece = tone_piece(Channels::Mono, 440.0, 0);

        assert_eq!(
            encoder.encode(&mono_piece),
            Err(AudioError::WrongPieceLength)
        );
    }

    #[test]
    fn a_missing_piece_is_covered_without_a_click() {
        let channels = Channels::Mono;
        let mut encoder = SoundEncoder::new(channels).unwrap();
        let mut decoder = SoundDecoder::new(channels).unwrap();
        let mut heard = Vec::new();
        for piece_number in 0..30 {
            let opus = encoder
                .encode(&tone_piece(channels, 300.0, piece_number))
                .unwrap();
            if piece_number == 20 {
                heard.extend(decoder.cover_a_missing_piece().unwrap());
            } else {
                heard.extend(decoder.decode(&opus).unwrap());
            }
        }
        let whole = original(channels, 300.0);

        let normal_step = largest_step(&whole, channels);
        let step_with_a_gap = largest_step(&heard[SAMPLES_PER_PIECE * 5..], channels);

        assert!(
            step_with_a_gap < normal_step * 2,
            "{step_with_a_gap} {normal_step}"
        );
    }

    #[test]
    fn a_long_gap_fades_to_silence() {
        let channels = Channels::Mono;
        let mut encoder = SoundEncoder::new(channels).unwrap();
        let mut decoder = SoundDecoder::new(channels).unwrap();
        for piece_number in 0..20 {
            let opus = encoder
                .encode(&tone_piece(channels, 300.0, piece_number))
                .unwrap();
            decoder.decode(&opus).unwrap();
        }

        let mut covered = Vec::new();
        for _ in 0..20 {
            covered.push(decoder.cover_a_missing_piece().unwrap());
        }

        assert!(loudness(&covered[0]) > 1_000.0);
        assert!(loudness(&covered[19]) < 100.0);
    }
}
