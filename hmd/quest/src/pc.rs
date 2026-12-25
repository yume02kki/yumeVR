//! Talks to the PC: pairs with it, sends your movement, and keeps what it sends back.

use crate::pc_link::PcLink;
use crate::sound::Sound;
use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Instant;
use yume_common::{Pose, eye_distance_in_tenths_of_a_millimetre};
use yume_net::{Connection, DEFAULT_UDP_PORT, NetError, SILENCE_LIMIT_NANOS};
use yume_pairing::{HmdSide, Pin, StoredKey, random_bytes, read_keys, write_keys};
use yume_protocol::{
    Arrival, DeviceStatus, FrameNumbers, Message, PoseMessage, Received, Vibration, VideoFrame,
    VideoReport,
};

/// The lenses click from one place to the next in steps bigger than this, in metres.
const LENSES_MOVED_BY: f32 = 0.0005;
const KEY_FILE: &str = "paired_pc";
/// Put the PC's address in this file when the HMD can't find the PC by itself.
const ADDRESS_FILE: &str = "pc.txt";
const PATIENCE_NANOS: u64 = 10_000_000_000;
const NANOS_BETWEEN_STATUS: u64 = 1_000_000_000;
const NANOS_BETWEEN_VIDEO_REPORTS: u64 = 200_000_000;
/// While the picture is broken, the PC hears about it this often.
const NANOS_BETWEEN_ASKING_FOR_A_PICTURE: u64 = 50_000_000;
const HEADS_REMEMBERED: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcStatus {
    NotAsked,
    ShowingPin(Pin),
    Connecting,
    Connected,
    CantReach,
}

/// What the Connected screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Numbers {
    pub frames_a_second: u64,
    /// From moving your head to seeing a picture drawn for that movement. None until one came.
    pub delay_millis: Option<u64>,
    /// How long a message takes to the PC and back.
    pub round_trip_millis: u64,
}

pub struct Pc {
    connection: Connection,
    pairing: HmdSide,
    key_file: PathBuf,
    hmd_name: String,
    clock: Instant,
    is_wanted: bool,
    trying_since_nanos: u64,
    session_started_nanos: Option<u64>,
    last_status_nanos: Option<u64>,
    vibrations: Vec<Vibration>,
    sound: Sound,
    video_frames: Vec<(u32, VideoFrame)>,
    /// The head positions sent lately, and when.
    heads_sent: VecDeque<(Pose, u64)>,
    newest_delay_millis: Option<u64>,
    frames_this_second: u64,
    numbers: Numbers,
    last_video_report_nanos: Option<u64>,
    frames_since_the_report: u16,
    frames_lost_since_the_report: u16,
    frame_numbers: FrameNumbers,
    /// Frames that never came whole, which the scene has not been told about yet.
    frames_lost_to_tell: u64,
    /// How far apart the lenses are set, in metres.
    eye_distance: Option<f32>,
    wants_a_whole_picture: bool,
}

impl Pc {
    /// The two folders are the app's own. Android gives every app a private and a shared one.
    pub fn new(private_folder: &Path, shared_folder: &Path, hmd_name: String) -> io::Result<Pc> {
        let link = PcLink::open(given_address(&shared_folder.join(ADDRESS_FILE)))?;
        let mut connection = Connection::new(Box::new(link));
        connection.accept_only_sealed(true);
        let key_file = private_folder.join(KEY_FILE);
        let stored = read_keys(&key_file).first().copied();
        let pairing = match stored {
            Some(stored) => HmdSide::new(stored.hmd_id, Some(stored.key)),
            None => HmdSide::new(random_bytes(), None),
        };
        Ok(Pc {
            connection,
            pairing,
            key_file,
            hmd_name,
            clock: Instant::now(),
            // An HMD that paired before connects again without being asked.
            is_wanted: stored.is_some(),
            trying_since_nanos: 0,
            session_started_nanos: None,
            last_status_nanos: None,
            vibrations: Vec::new(),
            sound: Sound::start(),
            video_frames: Vec::new(),
            heads_sent: VecDeque::new(),
            newest_delay_millis: None,
            frames_this_second: 0,
            numbers: Numbers::default(),
            last_video_report_nanos: None,
            frames_since_the_report: 0,
            frames_lost_since_the_report: 0,
            frame_numbers: FrameNumbers::default(),
            frames_lost_to_tell: 0,
            eye_distance: None,
            wants_a_whole_picture: false,
        })
    }

    pub fn connect(&mut self) {
        self.is_wanted = true;
        self.trying_since_nanos = self.now();
    }

    pub fn leave(&mut self) {
        self.is_wanted = false;
        self.drop_the_session();
    }

    /// Forgets the PC it paired with, so the next PC gets a new PIN.
    pub fn connect_to_another_pc(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.key_file)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("can't forget the old PC: {error}");
        }
        self.drop_the_session();
        self.pairing = HmdSide::new(random_bytes(), None);
        self.connect();
    }

    pub fn status(&self) -> PcStatus {
        if !self.is_wanted {
            return PcStatus::NotAsked;
        }
        if self.pairing.is_in_session() {
            return PcStatus::Connected;
        }
        if let Some(pin) = self.pairing.pin_to_show() {
            return PcStatus::ShowingPin(pin);
        }
        if self.now().saturating_sub(self.trying_since_nanos) > PATIENCE_NANOS {
            return PcStatus::CantReach;
        }
        PcStatus::Connecting
    }

    pub fn numbers(&self) -> Numbers {
        self.numbers
    }

    pub fn take_vibrations(&mut self) -> Vec<Vibration> {
        std::mem::take(&mut self.vibrations)
    }

    /// Each frame comes with the PC's counter, which says how new it is.
    pub fn take_video_frames(&mut self) -> Vec<(u32, VideoFrame)> {
        std::mem::take(&mut self.video_frames)
    }

    /// How many frames were lost on the way since this was last asked.
    pub fn take_frames_lost(&mut self) -> u64 {
        let newly_lost = std::mem::take(&mut self.frames_lost_to_tell);
        let counted = u16::try_from(newly_lost).unwrap_or(u16::MAX);
        self.frames_lost_since_the_report =
            self.frames_lost_since_the_report.saturating_add(counted);
        newly_lost
    }

    /// The PC draws the two eyes this far apart, in metres.
    /// Gives the distance to use. The measured one shakes a little, so the one told before is
    /// kept until the lenses have really been moved.
    pub fn tell_eye_distance(&mut self, measured: f32) -> f32 {
        match self.eye_distance {
            Some(told) if (measured - told).abs() < LENSES_MOVED_BY => told,
            _ => {
                println!("the eyes are {measured} m apart");
                self.eye_distance = Some(measured);
                measured
            }
        }
    }

    /// A frame builds on the one before it, so after a lost one only a whole picture looks right.
    pub fn want_a_whole_picture(&mut self, wanted: bool) {
        self.wants_a_whole_picture = wanted;
    }

    /// The PC says which head position a picture was drawn for, and we know when we sent it.
    pub fn a_picture_is_shown(&mut self, drawn_for: Pose) {
        let now = self.now();
        let sent = self.heads_sent.iter().find(|(head, _)| *head == drawn_for);
        if let Some((_, sent_nanos)) = sent {
            self.newest_delay_millis = Some(now.saturating_sub(*sent_nanos) / 1_000_000);
        }
    }

    /// Call this once for every picture the HMD shows.
    pub fn step(&mut self, movement: &PoseMessage) -> Result<(), NetError> {
        let now = self.now();
        self.receive_everything(now)?;
        if !self.is_wanted {
            return Ok(());
        }
        self.keep_pairing_going(now)?;
        if !self.pairing.is_in_session() {
            // What the mic heard before a PC listens is thrown away.
            while self.sound.next_mic_piece().is_some() {}
            return Ok(());
        }
        self.connection.send(&Message::Pose(*movement), now)?;
        self.remember_the_head(movement, now);
        while let Some(opus) = self.sound.next_mic_piece() {
            self.connection.send(&Message::MicSound { opus }, now)?;
        }
        self.send_status_if_due(now)?;
        self.send_video_report_if_due(now)
    }

    fn now(&self) -> u64 {
        self.clock.elapsed().as_nanos() as u64
    }

    fn remember_the_head(&mut self, movement: &PoseMessage, now: u64) {
        let Some(head) = movement.head else {
            return;
        };
        self.heads_sent.push_back((head, now));
        if self.heads_sent.len() > HEADS_REMEMBERED {
            self.heads_sent.pop_front();
        }
    }

    fn drop_the_session(&mut self) {
        self.pairing.the_session_was_lost();
        self.connection.end_session();
        self.session_started_nanos = None;
    }

    fn receive_everything(&mut self, now: u64) -> Result<(), NetError> {
        loop {
            match self.connection.poll(now) {
                Ok(Some(received)) => self.handle(received, now)?,
                Ok(None) => return Ok(()),
                Err(NetError::BadPacket(_)) => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn handle(&mut self, received: Received, now: u64) -> Result<(), NetError> {
        if !self.is_wanted {
            return Ok(());
        }
        if received.message.message_type().is_sent_before_a_session() {
            return self.handle_pairing(&received.message, now);
        }
        match received.message {
            Message::Vibration(vibration) => self.vibrations.push(vibration),
            Message::GameSound { opus } => self.sound.play(opus),
            Message::VideoFrame(frame) => {
                // The numbers of the frames show when one never came, or came too late.
                let Arrival::Next { frames_lost } = self.frame_numbers.take(frame.number) else {
                    return Ok(());
                };
                if frames_lost > 0 {
                    let number = frame.number;
                    let in_pieces = self.connection.incomplete_messages();
                    println!(
                        "{frames_lost} video frames before number {number} never came, \
                         {in_pieces} messages so far had packets missing"
                    );
                }
                self.frames_lost_to_tell += u64::from(frames_lost);
                self.frames_this_second += 1;
                self.frames_since_the_report = self.frames_since_the_report.saturating_add(1);
                self.video_frames.push((received.counter, frame));
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_pairing(&mut self, message: &Message, now: u64) -> Result<(), NetError> {
        let answer = self.pairing.handle(message);
        if answer.newly_paired {
            self.remember_the_pc();
        }
        if let Some(session) = answer.session {
            self.connection.start_session(session);
            self.session_started_nanos = Some(now);
            println!("connected to the PC");
        }
        match answer.send {
            Some(message) => self.connection.send(&message, now),
            None => Ok(()),
        }
    }

    fn remember_the_pc(&self) {
        let Some(key) = self.pairing.pair_key() else {
            return;
        };
        let stored = StoredKey {
            hmd_id: self.pairing.id(),
            key,
        };
        match write_keys(&self.key_file, &[stored]) {
            Ok(()) => println!("paired with the PC"),
            Err(error) => eprintln!("paired, but can't save the key: {error}"),
        }
    }

    fn keep_pairing_going(&mut self, now: u64) -> Result<(), NetError> {
        if self.session_is_lost(now) {
            println!("lost the PC, asking for it again");
            self.drop_the_session();
            self.trying_since_nanos = now;
        }
        match self.pairing.step(now) {
            Some(message) => self.connection.send(&message, now),
            None => Ok(()),
        }
    }

    fn session_is_lost(&self, now: u64) -> bool {
        let Some(session_started_nanos) = self.session_started_nanos else {
            return false;
        };
        let session_age = now.saturating_sub(session_started_nanos);
        session_age > SILENCE_LIMIT_NANOS && !self.connection.is_connected(now)
    }

    fn send_status_if_due(&mut self, now: u64) -> Result<(), NetError> {
        if let Some(last_status_nanos) = self.last_status_nanos
            && now.saturating_sub(last_status_nanos) < NANOS_BETWEEN_STATUS
        {
            return Ok(());
        }
        self.last_status_nanos = Some(now);
        self.numbers = Numbers {
            frames_a_second: std::mem::take(&mut self.frames_this_second),
            delay_millis: self.newest_delay_millis.take(),
            round_trip_millis: match self.connection.clock_check() {
                Some(check) => check.round_trip_nanos / 1_000_000,
                None => 0,
            },
        };
        // The Quest only tells Java apps how full its batteries are.
        let status = DeviceStatus {
            head_battery: None,
            left_battery: None,
            right_battery: None,
            eye_distance: self
                .eye_distance
                .map(eye_distance_in_tenths_of_a_millimetre),
            name: self.hmd_name.clone(),
        };
        self.connection.send(&Message::DeviceStatus(status), now)
    }
}

impl Pc {
    fn send_video_report_if_due(&mut self, now: u64) -> Result<(), NetError> {
        let wait = match self.wants_a_whole_picture {
            true => NANOS_BETWEEN_ASKING_FOR_A_PICTURE,
            false => NANOS_BETWEEN_VIDEO_REPORTS,
        };
        if let Some(last_report_nanos) = self.last_video_report_nanos
            && now.saturating_sub(last_report_nanos) < wait
        {
            return Ok(());
        }
        self.last_video_report_nanos = Some(now);
        let report = VideoReport {
            frames_received: std::mem::take(&mut self.frames_since_the_report),
            frames_lost: std::mem::take(&mut self.frames_lost_since_the_report),
            wants_a_whole_picture: self.wants_a_whole_picture,
        };
        self.connection.send(&Message::VideoReport(report), now)
    }
}

/// The file holds an address such as 192.168.1.20, with or without a port.
fn given_address(file: &Path) -> Option<SocketAddr> {
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim();
    let address = match text.contains(':') {
        true => text.to_socket_addrs().ok()?.next(),
        false => (text, DEFAULT_UDP_PORT).to_socket_addrs().ok()?.next(),
    };
    println!("using the PC address from {}: {address:?}", file.display());
    address
}
