use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

const SPEAKER: &str = "yumevr_speaker";
const MIC_INPUT: &str = "yumevr_mic_input";
const MIC: &str = "yumevr_mic";
const STEREO_PIECE_BYTES: usize = 480 * 2 * 2;
const SAMPLE_FORMAT: [&str; 3] = ["--format=s16le", "--rate=48000", "--raw"];
const CLEAN_UP: &str = "cat > /dev/null
pactl set-default-sink \"$1\"
pactl list short modules | grep yumevr_ | cut -f1 | while read module; do
    pactl unload-module \"$module\"
done";

pub struct SoundDevices {
    normal_speakers: String,
    recorder: Child,
    recorded: Receiver<Vec<i16>>,
    mic_player: Child,
    mic_input: ChildStdin,
    mic_works: bool,
    cleaner: Child,
    held_open_for_the_cleaner: Option<ChildStdin>,
}

impl SoundDevices {
    pub fn open() -> Result<SoundDevices, String> {
        unload_leftovers()?;
        let normal_speakers = pactl(&["get-default-sink"])?;
        let (cleaner, held_open_for_the_cleaner) = start_cleaner(&normal_speakers)?;
        let made = make_devices();
        let started = match made {
            Ok(()) => start_recorder().and_then(|recorder| Ok((recorder, start_mic_player()?))),
            Err(why) => Err(why),
        };
        let ((recorder, recorded), (mic_player, mic_input)) = match started {
            Ok(started) => started,
            Err(why) => {
                drop(held_open_for_the_cleaner);
                return Err(why);
            }
        };
        Ok(SoundDevices {
            normal_speakers,
            recorder,
            recorded,
            mic_player,
            mic_input,
            mic_works: true,
            cleaner,
            held_open_for_the_cleaner: Some(held_open_for_the_cleaner),
        })
    }

    pub fn send_pc_sound_to_the_hmd(&mut self) {
        if let Err(why) = pactl(&["set-default-sink", SPEAKER]) {
            println!("could not switch the PC's sound to the HMD: {why}");
        }
    }

    pub fn give_back_the_speakers(&mut self) {
        if let Err(why) = pactl(&["set-default-sink", &self.normal_speakers]) {
            println!("could not switch the PC's sound back: {why}");
        }
    }

    pub fn recorded_pieces(&mut self) -> Vec<Vec<i16>> {
        let mut pieces = Vec::new();
        while let Ok(piece) = self.recorded.try_recv() {
            pieces.push(piece);
        }
        pieces
    }

    pub fn play_into_the_mic(&mut self, piece: &[i16]) {
        if !self.mic_works {
            return;
        }
        let mut bytes = Vec::new();
        for sample in piece {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        if let Err(error) = self.mic_input.write_all(&bytes) {
            println!("the virtual mic stopped: {error}");
            self.mic_works = false;
        }
    }
}

impl Drop for SoundDevices {
    fn drop(&mut self) {
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
        let _ = self.mic_player.kill();
        let _ = self.mic_player.wait();
        self.held_open_for_the_cleaner = None;
        let _ = self.cleaner.wait();
    }
}

fn make_devices() -> Result<(), String> {
    let speaker = format!("sink_name={SPEAKER}");
    let mic_input = format!("sink_name={MIC_INPUT}");
    let mic = format!("source_name={MIC}");
    let mic_master = format!("master={MIC_INPUT}.monitor");
    pactl(&[
        "load-module",
        "module-null-sink",
        &speaker,
        "sink_properties=device.description=yumeVR",
    ])?;
    pactl(&[
        "load-module",
        "module-null-sink",
        &mic_input,
        "sink_properties=device.description=yumeVR-microphone-input",
    ])?;
    pactl(&[
        "load-module",
        "module-remap-source",
        &mic_master,
        &mic,
        "source_properties=device.description=yumeVR-microphone",
    ])?;
    Ok(())
}

fn start_cleaner(normal_speakers: &str) -> Result<(Child, ChildStdin), String> {
    let started = Command::new("sh")
        .args(["-c", CLEAN_UP, "yume-server", normal_speakers])
        .stdin(Stdio::piped())
        .spawn();
    let mut cleaner = started.map_err(|error| format!("could not start sh: {error}"))?;
    match cleaner.stdin.take() {
        Some(held_open) => Ok((cleaner, held_open)),
        None => Err(String::from("could not reach sh")),
    }
}

fn start_recorder() -> Result<(Child, Receiver<Vec<i16>>), String> {
    let device = format!("--device={SPEAKER}.monitor");
    let started = Command::new("parec")
        .arg(&device)
        .args(SAMPLE_FORMAT)
        .args(["--channels=2", "--latency-msec=10"])
        .stdout(Stdio::piped())
        .spawn();
    let mut recorder = started.map_err(|error| format!("could not start parec: {error}"))?;
    let Some(output) = recorder.stdout.take() else {
        return Err(String::from("could not reach parec"));
    };
    let (sender, receiver) = channel();
    std::thread::spawn(move || pass_on_pieces(output, sender));
    Ok((recorder, receiver))
}

fn pass_on_pieces(mut output: impl Read, sender: Sender<Vec<i16>>) {
    let mut bytes = [0; STEREO_PIECE_BYTES];
    while output.read_exact(&mut bytes).is_ok() {
        let mut piece = Vec::new();
        let mut place = 0;
        while place < bytes.len() {
            piece.push(i16::from_le_bytes([bytes[place], bytes[place + 1]]));
            place += 2;
        }
        if sender.send(piece).is_err() {
            return;
        }
    }
}

fn start_mic_player() -> Result<(Child, ChildStdin), String> {
    let device = format!("--device={MIC_INPUT}");
    let started = Command::new("pacat")
        .arg("--playback")
        .arg(&device)
        .args(SAMPLE_FORMAT)
        .args(["--channels=1", "--latency-msec=20"])
        .stdin(Stdio::piped())
        .spawn();
    let mut player = started.map_err(|error| format!("could not start pacat: {error}"))?;
    match player.stdin.take() {
        Some(input) => Ok((player, input)),
        None => Err(String::from("could not reach pacat")),
    }
}

fn unload_leftovers() -> Result<(), String> {
    let modules = pactl(&["list", "short", "modules"])?;
    for line in modules.lines() {
        if line.contains("yumevr_")
            && let Some(number) = line.split_whitespace().next()
        {
            pactl(&["unload-module", number])?;
        }
    }
    Ok(())
}

fn pactl(arguments: &[&str]) -> Result<String, String> {
    let ran = Command::new("pactl").args(arguments).output();
    let output = ran.map_err(|error| format!("could not run pactl: {error}"))?;
    if !output.status.success() {
        let complaint = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "pactl {}: {}",
            arguments.join(" "),
            complaint.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_bytes_are_passed_on_as_whole_pieces() {
        let mut bytes = Vec::new();
        for sample in 0..(960 * 2 + 100) as i16 {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let (sender, receiver) = channel();

        pass_on_pieces(&bytes[..], sender);

        let first = receiver.recv().unwrap();
        let second = receiver.recv().unwrap();
        assert_eq!(first.len(), 960);
        assert_eq!((first[0], first[959], second[0]), (0, 959, 960));
        assert!(receiver.recv().is_err());
    }
}
