use yume_audio::{AudioError, Channels, PieceClock, Playback, SoundEncoder};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundStatus {
    pub game_pieces_sent: u64,
    pub mic_pieces_received: u64,
    pub mic_gaps_covered: u64,
}

pub struct SoundStreams {
    game_encoder: SoundEncoder,
    mic: Playback,
    mic_clock: PieceClock,
    newest_mic_counter: Option<u32>,
    status: SoundStatus,
}

impl SoundStreams {
    pub fn new() -> Result<SoundStreams, AudioError> {
        Ok(SoundStreams {
            game_encoder: SoundEncoder::new(Channels::Stereo)?,
            mic: Playback::new(Channels::Mono)?,
            mic_clock: PieceClock::default(),
            newest_mic_counter: None,
            status: SoundStatus::default(),
        })
    }

    pub fn status(&self) -> SoundStatus {
        let mut status = self.status;
        status.mic_gaps_covered = self.mic.pieces_covered();
        status
    }

    pub fn compress_game_sound(&mut self, piece: &[i16]) -> Option<Vec<u8>> {
        let opus = self.game_encoder.encode(piece).ok()?;
        self.status.game_pieces_sent += 1;
        Some(opus)
    }

    pub fn add_mic_sound(&mut self, opus: Vec<u8>, counter: u32) {
        if let Some(newest) = self.newest_mic_counter
            && counter <= newest
        {
            return;
        }
        self.newest_mic_counter = Some(counter);
        self.status.mic_pieces_received += 1;
        self.mic.add(opus);
    }

    pub fn forget_the_hmd(&mut self) {
        self.newest_mic_counter = None;
    }

    pub fn mic_pieces_due(&mut self, now_nanos: u64) -> Vec<Vec<i16>> {
        let mut pieces = Vec::new();
        for _ in 0..self.mic_clock.pieces_due(now_nanos) {
            pieces.push(self.mic.next_piece());
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_audio::{loudness, tone_piece};

    const TEN_MILLIS: u64 = 10_000_000;

    fn mic_tone(encoder: &mut SoundEncoder, piece_number: u64) -> Vec<u8> {
        let piece = tone_piece(Channels::Mono, 300.0, piece_number);
        encoder.encode(&piece).unwrap()
    }

    #[test]
    fn without_an_hmd_the_mic_gives_silence_at_the_usual_pace() {
        let mut streams = SoundStreams::new().unwrap();
        streams.mic_pieces_due(0);

        let pieces = streams.mic_pieces_due(3 * TEN_MILLIS);

        assert_eq!(pieces, vec![vec![0; 480]; 3]);
    }

    #[test]
    fn mic_sound_from_the_hmd_comes_out_of_the_mic() {
        let mut streams = SoundStreams::new().unwrap();
        let mut encoder = SoundEncoder::new(Channels::Mono).unwrap();
        streams.mic_pieces_due(0);
        let mut heard = Vec::new();

        for piece_number in 0..30 {
            streams.add_mic_sound(mic_tone(&mut encoder, piece_number), piece_number as u32);
            for piece in streams.mic_pieces_due((piece_number + 1) * TEN_MILLIS) {
                heard.extend(piece);
            }
        }

        assert!(loudness(&heard[480 * 10..]) > 4_000.0);
        assert_eq!(streams.status().mic_pieces_received, 30);
        assert_eq!(streams.status().mic_gaps_covered, 0);
    }

    #[test]
    fn mic_sound_that_arrives_late_is_dropped() {
        let mut streams = SoundStreams::new().unwrap();
        let mut encoder = SoundEncoder::new(Channels::Mono).unwrap();

        streams.add_mic_sound(mic_tone(&mut encoder, 0), 8);
        streams.add_mic_sound(mic_tone(&mut encoder, 1), 7);
        streams.add_mic_sound(mic_tone(&mut encoder, 2), 8);

        assert_eq!(streams.status().mic_pieces_received, 1);
    }

    #[test]
    fn an_hmd_that_comes_back_can_start_its_counter_again() {
        let mut streams = SoundStreams::new().unwrap();
        let mut encoder = SoundEncoder::new(Channels::Mono).unwrap();
        streams.add_mic_sound(mic_tone(&mut encoder, 0), 500);

        streams.forget_the_hmd();
        streams.add_mic_sound(mic_tone(&mut encoder, 1), 1);

        assert_eq!(streams.status().mic_pieces_received, 2);
    }

    #[test]
    fn game_sound_is_compressed_and_counted() {
        let mut streams = SoundStreams::new().unwrap();
        let piece = tone_piece(Channels::Stereo, 440.0, 0);

        let opus = streams.compress_game_sound(&piece).unwrap();

        assert!(opus.len() < 400);
        assert_eq!(streams.compress_game_sound(&[0; 7]), None);
        assert_eq!(streams.status().game_pieces_sent, 1);
    }
}
