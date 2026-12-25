//! Plays the game's sound in the HMD and sends the mic to the PC, on a thread of its own.
//!
//! Android's calls to play and to record take a pointer and a count of frames, so they are
//! unsafe. They are sound here because each one is given a list that holds at least that many
//! frames. A frame is two numbers of the game's sound, left and right, or one number of the mic.

use ndk::audio::{
    AudioDirection, AudioFormat, AudioInputPreset, AudioPerformanceMode, AudioStream,
    AudioStreamBuilder,
};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use yume_audio::{Channels, Playback, SAMPLE_RATE, SAMPLES_PER_PIECE, SoundEncoder};

/// Android keeps this many pieces ready to play. Fewer crackles, more plays late.
const PIECES_KEPT_READY: usize = 3;
/// Playing waits for room, and that is what keeps the thread in time. A piece is 10 ms.
const LONGEST_WAIT_TO_PLAY_NANOS: i64 = 100_000_000;
const DONT_WAIT: i64 = 0;

pub struct Sound {
    to_play: Sender<Vec<u8>>,
    from_the_mic: Receiver<Vec<u8>>,
}

impl Sound {
    /// Sound that fails to start is only told in the log. Everything else goes on without it.
    pub fn start() -> Sound {
        let (to_play, game_sound) = channel();
        let (mic_sound, from_the_mic) = channel();
        std::thread::spawn(move || {
            if let Err(problem) = play_and_record(game_sound, mic_sound) {
                println!("the sound stopped: {problem}");
            }
        });
        Sound {
            to_play,
            from_the_mic,
        }
    }

    /// Takes one piece of the game's sound, as the PC sent it.
    pub fn play(&mut self, opus: Vec<u8>) {
        let _ = self.to_play.send(opus);
    }

    /// The next piece of the mic's sound, ready to send. None when there is no new one.
    pub fn next_mic_piece(&mut self) -> Option<Vec<u8>> {
        self.from_the_mic.try_recv().ok()
    }
}

struct Mic {
    stream: AudioStream,
    encoder: SoundEncoder,
    piece: Vec<i16>,
    samples_heard: usize,
}

fn play_and_record(
    game_sound: Receiver<Vec<u8>>,
    mic_sound: Sender<Vec<u8>>,
) -> Result<(), String> {
    let speakers = open_the_speakers().map_err(|error| format!("no speakers: {error}"))?;
    let mut playback = Playback::new(Channels::Stereo).map_err(|error| format!("{error:?}"))?;
    let mut mic = open_the_mic();
    loop {
        loop {
            match game_sound.try_recv() {
                Ok(opus) => playback.add(opus),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        let piece = playback.next_piece();
        // SAFETY: a stereo piece holds SAMPLES_PER_PIECE frames of two numbers each.
        let played = unsafe {
            speakers.write(
                piece.as_ptr().cast(),
                SAMPLES_PER_PIECE as i32,
                LONGEST_WAIT_TO_PLAY_NANOS,
            )
        };
        played.map_err(|error| format!("the speakers failed: {error}"))?;
        if let Some(listening) = &mut mic
            && send_what_the_mic_heard(listening, &mic_sound).is_err()
        {
            println!("the mic stopped");
            mic = None;
        }
    }
}

fn open_the_speakers() -> ndk::audio::Result<AudioStream> {
    let speakers = AudioStreamBuilder::new()?
        .direction(AudioDirection::Output)
        .sample_rate(SAMPLE_RATE as i32)
        .channel_count(Channels::Stereo.count() as i32)
        .format(AudioFormat::PCM_I16)
        .performance_mode(AudioPerformanceMode::LowLatency)
        .open_stream()?;
    speakers.set_buffer_size_in_frames((SAMPLES_PER_PIECE * PIECES_KEPT_READY) as i32)?;
    speakers.request_start()?;
    Ok(speakers)
}

/// None when Android gives no mic, for example because the permission was refused.
fn open_the_mic() -> Option<Mic> {
    let opened = AudioStreamBuilder::new().and_then(|builder| {
        builder
            .direction(AudioDirection::Input)
            .sample_rate(SAMPLE_RATE as i32)
            .channel_count(Channels::Mono.count() as i32)
            .format(AudioFormat::PCM_I16)
            .input_preset(AudioInputPreset::VoiceCommunication)
            .open_stream()
    });
    let stream = match opened {
        Ok(stream) => stream,
        Err(error) => {
            println!("no mic: {error}");
            return None;
        }
    };
    if let Err(error) = stream.request_start() {
        println!("the mic did not start: {error}");
        return None;
    }
    Some(Mic {
        stream,
        encoder: SoundEncoder::new(Channels::Mono).ok()?,
        piece: vec![0; SAMPLES_PER_PIECE],
        samples_heard: 0,
    })
}

/// Reads all the mic has heard, and sends every whole piece of it. An error means the mic or
/// the rest of the app is gone.
fn send_what_the_mic_heard(mic: &mut Mic, mic_sound: &Sender<Vec<u8>>) -> Result<(), ()> {
    loop {
        let rest = &mut mic.piece[mic.samples_heard..];
        // SAFETY: `rest` holds `rest.len()` frames of one number each.
        let heard = unsafe {
            mic.stream
                .read(rest.as_mut_ptr().cast(), rest.len() as i32, DONT_WAIT)
        };
        let heard = heard.map_err(|_| ())? as usize;
        mic.samples_heard += heard;
        if mic.samples_heard < SAMPLES_PER_PIECE {
            return Ok(());
        }
        mic.samples_heard = 0;
        let opus = mic.encoder.encode(&mic.piece).map_err(|_| ())?;
        mic_sound.send(opus).map_err(|_| ())?;
    }
}
