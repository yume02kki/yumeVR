use crate::AudioError;
use crate::codec::{Channels, SoundDecoder};
use std::collections::VecDeque;

const MOST_PIECES_WAITING: usize = 8;
const PIECES_TO_COVER: u32 = 10;
const PIECES_TO_START_WITH: usize = 3;

pub struct Playback {
    decoder: SoundDecoder,
    channels: Channels,
    waiting: VecDeque<Vec<u8>>,
    missing_in_a_row: u32,
    is_playing: bool,
    pieces_covered: u64,
}

impl Playback {
    pub fn new(channels: Channels) -> Result<Playback, AudioError> {
        Ok(Playback {
            decoder: SoundDecoder::new(channels)?,
            channels,
            waiting: VecDeque::new(),
            missing_in_a_row: 0,
            is_playing: false,
            pieces_covered: 0,
        })
    }

    pub fn add(&mut self, opus: Vec<u8>) {
        if self.waiting.len() == MOST_PIECES_WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back(opus);
    }

    pub fn pieces_covered(&self) -> u64 {
        self.pieces_covered
    }

    pub fn next_piece(&mut self) -> Vec<i16> {
        if !self.is_playing && self.waiting.len() < PIECES_TO_START_WITH {
            return self.silence();
        }
        self.is_playing = true;
        if let Some(opus) = self.waiting.pop_front()
            && let Ok(piece) = self.decoder.decode(&opus)
        {
            self.missing_in_a_row = 0;
            return piece;
        }
        self.missing_in_a_row += 1;
        self.pieces_covered += 1;
        if self.missing_in_a_row == PIECES_TO_COVER {
            self.is_playing = false;
        }
        match self.decoder.cover_a_missing_piece() {
            Ok(piece) => piece,
            Err(_) => self.silence(),
        }
    }

    fn silence(&self) -> Vec<i16> {
        vec![0; self.channels.piece_length()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::SoundEncoder;
    use crate::tone::{loudness, tone_piece};

    fn tone(encoder: &mut SoundEncoder, piece_number: u64) -> Vec<u8> {
        let piece = tone_piece(Channels::Mono, 300.0, piece_number);
        encoder.encode(&piece).unwrap()
    }

    fn playback_after_some_tone() -> (Playback, SoundEncoder) {
        let mut encoder = SoundEncoder::new(Channels::Mono).unwrap();
        let mut playback = Playback::new(Channels::Mono).unwrap();
        for piece_number in 0..20 {
            playback.add(tone(&mut encoder, piece_number));
            playback.next_piece();
        }
        while !playback.waiting.is_empty() {
            playback.next_piece();
        }
        (playback, encoder)
    }

    #[test]
    fn before_any_sound_arrives_there_is_silence() {
        let mut playback = Playback::new(Channels::Stereo).unwrap();

        let piece = playback.next_piece();

        assert_eq!(piece, vec![0; 960]);
        assert_eq!(playback.pieces_covered(), 0);
    }

    #[test]
    fn playing_starts_once_a_few_pieces_are_waiting() {
        let mut encoder = SoundEncoder::new(Channels::Mono).unwrap();
        let mut playback = Playback::new(Channels::Mono).unwrap();

        playback.add(tone(&mut encoder, 0));
        playback.add(tone(&mut encoder, 1));
        let too_early = playback.next_piece();
        playback.add(tone(&mut encoder, 2));
        playback.next_piece();
        let playing = playback.next_piece();

        assert_eq!(too_early, vec![0; 480]);
        assert!(loudness(&playing) > 1_000.0);
        assert_eq!(playback.pieces_covered(), 0);
    }

    #[test]
    fn pieces_play_in_the_order_they_arrived() {
        let (mut playback, mut encoder) = playback_after_some_tone();

        playback.add(tone(&mut encoder, 20));
        let piece = playback.next_piece();

        assert!(loudness(&piece) > 4_000.0);
        assert_eq!(playback.pieces_covered(), 0);
    }

    #[test]
    fn a_missing_piece_is_covered_and_counted() {
        let (mut playback, _encoder) = playback_after_some_tone();

        let covered = playback.next_piece();

        assert!(loudness(&covered) > 1_000.0);
        assert_eq!(playback.pieces_covered(), 1);
    }

    #[test]
    fn after_a_long_gap_there_is_plain_silence() {
        let (mut playback, _encoder) = playback_after_some_tone();

        for _ in 0..PIECES_TO_COVER {
            playback.next_piece();
        }
        let piece = playback.next_piece();

        assert_eq!(piece, vec![0; 480]);
        assert_eq!(playback.pieces_covered(), PIECES_TO_COVER as u64);
    }

    #[test]
    fn sound_that_waited_too_long_is_dropped() {
        let (mut playback, mut encoder) = playback_after_some_tone();

        for piece_number in 20..40 {
            playback.add(tone(&mut encoder, piece_number));
        }
        let mut played = 0;
        playback.next_piece();
        while playback.pieces_covered() == 0 {
            played += 1;
            playback.next_piece();
        }

        assert_eq!(played, MOST_PIECES_WAITING);
    }

    #[test]
    fn data_that_is_not_opus_is_covered_like_a_missing_piece() {
        let (mut playback, _encoder) = playback_after_some_tone();

        playback.add(vec![0xFF; 3]);
        playback.next_piece();

        assert_eq!(playback.pieces_covered(), 1);
    }
}
