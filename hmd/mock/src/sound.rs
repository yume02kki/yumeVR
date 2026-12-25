use yume_audio::{
    AudioError, Channels, PieceClock, Playback, SAMPLE_RATE, Sound, SoundEncoder, loudness, pitch,
};

const SAMPLES_REMEMBERED: usize = SAMPLE_RATE as usize * 2;

pub struct MockSound {
    clock: PieceClock,
    playback: Playback,
    heard: Vec<i16>,
    mic_encoder: SoundEncoder,
    mic_sound: Vec<i16>,
    mic_place: usize,
    muted: bool,
}

impl MockSound {
    pub fn new() -> Result<MockSound, AudioError> {
        Ok(MockSound {
            clock: PieceClock::default(),
            playback: Playback::new(Channels::Stereo)?,
            heard: Vec::new(),
            mic_encoder: SoundEncoder::new(Channels::Mono)?,
            mic_sound: Vec::new(),
            mic_place: 0,
            muted: false,
        })
    }

    pub fn speak(&mut self, sound: &Sound) {
        self.mic_sound = Vec::new();
        self.mic_place = 0;
        let count = sound.channels.count();
        let mut place = 0;
        while place < sound.samples.len() {
            self.mic_sound.push(sound.samples[place]);
            place += count;
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn add_game_sound(&mut self, opus: Vec<u8>) {
        self.playback.add(opus);
    }

    pub fn pieces_due(&mut self, now_nanos: u64) -> u32 {
        self.clock.pieces_due(now_nanos)
    }

    pub fn play_next_piece(&mut self) {
        let piece = self.playback.next_piece();
        self.heard.extend(piece);
        if self.heard.len() > SAMPLES_REMEMBERED {
            let extra = self.heard.len() - SAMPLES_REMEMBERED;
            self.heard.drain(..extra);
        }
    }

    pub fn next_mic_piece(&mut self) -> Option<Vec<u8>> {
        let length = Channels::Mono.piece_length();
        if self.mic_sound.len() < length {
            return None;
        }
        if self.mic_place + length > self.mic_sound.len() {
            self.mic_place = 0;
        }
        let piece = &self.mic_sound[self.mic_place..self.mic_place + length];
        self.mic_place += length;
        if self.muted {
            return None;
        }
        self.mic_encoder.encode(piece).ok()
    }

    pub fn loudness_heard(&self) -> f32 {
        loudness(&self.heard)
    }

    pub fn pitch_heard(&self) -> f32 {
        pitch(&self.heard, Channels::Stereo)
    }

    pub fn gaps_covered(&self) -> u64 {
        self.playback.pieces_covered()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yume_audio::tone_piece;

    fn one_second_of_tone() -> Sound {
        let mut samples = Vec::new();
        for piece_number in 0..100 {
            samples.extend(tone_piece(Channels::Mono, 300.0, piece_number));
        }
        Sound {
            channels: Channels::Mono,
            samples,
        }
    }

    #[test]
    fn game_sound_that_arrives_is_heard_with_its_pitch() {
        let mut sound = MockSound::new().unwrap();
        let mut encoder = SoundEncoder::new(Channels::Stereo).unwrap();

        for piece_number in 0..100 {
            let piece = tone_piece(Channels::Stereo, 440.0, piece_number);
            sound.add_game_sound(encoder.encode(&piece).unwrap());
            sound.play_next_piece();
        }

        assert!(sound.loudness_heard() > 4_000.0);
        assert!((sound.pitch_heard() - 440.0).abs() < 15.0);
    }

    #[test]
    fn without_a_sound_to_say_the_mic_sends_nothing() {
        let mut sound = MockSound::new().unwrap();

        assert_eq!(sound.next_mic_piece(), None);
    }

    #[test]
    fn the_mic_sound_repeats_when_it_ends() {
        let mut sound = MockSound::new().unwrap();
        sound.speak(&one_second_of_tone());

        for _ in 0..250 {
            assert!(sound.next_mic_piece().is_some());
        }
    }

    #[test]
    fn a_muted_mic_gives_no_pieces() {
        let mut sound = MockSound::new().unwrap();
        sound.speak(&one_second_of_tone());

        sound.set_muted(true);
        let while_muted = sound.next_mic_piece();
        sound.set_muted(false);
        let afterwards = sound.next_mic_piece();

        assert_eq!(while_muted, None);
        assert!(afterwards.is_some());
    }

    #[test]
    fn a_stereo_file_is_spoken_from_its_left_side() {
        let mut sound = MockSound::new().unwrap();
        let stereo = Sound {
            channels: Channels::Stereo,
            samples: vec![1, 100, 2, 200, 3, 300],
        };

        sound.speak(&stereo);

        assert_eq!(sound.mic_sound, [1, 2, 3]);
    }
}
