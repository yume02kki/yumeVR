use crate::server::{PairingStatus, Server, ServerError};
use crate::sound_devices::SoundDevices;
use crate::status::Status;
use crate::test_picture::{PICTURE_HEIGHT, PICTURE_WIDTH};
use crate::video_stream::{CARD_SETTINGS, HMD_PICTURE_HEIGHT, HMD_PICTURE_WIDTH};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use yume_common::{
    DRAWN_EYE_HEIGHT, DRAWN_EYE_WIDTH, Eye, PcTime, SENT_EYE_HEIGHT, TrackerPoses, squeeze_for,
};
use yume_compositor::{Compositor, EyeSqueeze};
use yume_ipc::{IpcServer, default_socket_path};
use yume_net::{Connection, UdpLink};
use yume_pairing::{Pin, config_file, read_keys, write_keys};
use yume_plugins::{PluginStatus, Plugins};
use yume_protocol::DeviceStatus;
use yume_trackers::Trackers;
use yume_video::{CardEncoder, CardPicture, VideoError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub port: u16,
    pub software: bool,
    pub only_paired_hmds: bool,
    pub pretend_trackers: bool,
    pub vive_trackers: bool,
}

const PAIRED_HMDS_FILE: &str = "paired_hmds";
const ONLY_PAIRED_HMDS_FILE: &str = "only_paired_hmds";
const SOUND_STAYS_ON_THE_PC_FILE: &str = "sound_stays_on_the_pc";
const PLUGINS_FOLDER: &str = "plugins";
const PLUGINS_OFF_FILE: &str = "plugins_off";
const LIGHTHOUSE_PROGRAM: &str = "yume-lighthouse";
const TRACKER_ROLES_FILE: &str = "trackers";

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub status: Status,
    pub devices: Option<DeviceStatus>,
    pub pairing: PairingStatus,
    pub left_hand_tracked: bool,
    pub right_hand_tracked: bool,
    pub trackers: TrackerPoses,
    pub plugins: Vec<PluginStatus>,
    pub menu_is_open: bool,
    pub mic_is_muted: bool,
    pub games: usize,
    pub showing_a_game: bool,
    pub sound_works: bool,
    pub pc_sound_goes_to_the_hmd: bool,
    pub encodes_on_the_card: bool,
    pub reads_vive_trackers: bool,
    pub pairs_trackers: bool,
}

pub struct RunningServer {
    server: Server,
    ipc: IpcServer,
    started: Instant,
    sound_works: bool,
    pc_sound_goes_to_the_hmd: bool,
    encodes_on_the_card: bool,
    reads_vive_trackers: bool,
    pairs_trackers: bool,
}

impl RunningServer {
    pub fn start(setup: Setup) -> Result<RunningServer, String> {
        let port = setup.port;
        let link = UdpLink::listen(port)
            .map_err(|error| format!("could not listen on port {port}: {error}"))?;
        let mut server = Server::new(Connection::new(Box::new(link)))
            .map_err(|error| format!("could not start the encoders: {error:?}"))?;
        server.use_paired_hmds(read_keys(&config_file(PAIRED_HMDS_FILE)));
        let only_paired_hmds =
            setup.only_paired_hmds || config_file(ONLY_PAIRED_HMDS_FILE).exists();
        server.require_pairing(only_paired_hmds);
        if setup.pretend_trackers {
            println!("pretend trackers hang under the head: waist, left foot, right foot");
            server.use_trackers(Trackers::pretend());
        }
        let reads_vive_trackers = setup.vive_trackers && use_vive_trackers(&mut server, false);
        let plugins_folder = config_file(PLUGINS_FOLDER);
        let plugins = Plugins::in_folder(&plugins_folder, &config_file(PLUGINS_OFF_FILE));
        for plugin in plugins.statuses(0) {
            println!("plugin {}: {:?}", plugin.name, plugin.state);
        }
        println!("plugins are the programs in {}", plugins_folder.display());
        server.use_plugins(plugins);
        let encodes_on_the_card = show_games(&mut server, setup.software);
        let sound_works = use_sound_devices(&mut server);
        let pc_sound_goes_to_the_hmd = !config_file(SOUND_STAYS_ON_THE_PC_FILE).exists();
        server.send_pc_sound_to_the_hmd(pc_sound_goes_to_the_hmd);
        let socket_path = default_socket_path();
        let ipc = IpcServer::listen(&socket_path).map_err(|error| {
            format!(
                "could not open {} for games: {error}",
                socket_path.display()
            )
        })?;
        println!("yume-server is listening on UDP port {port}");
        println!("games can connect at {}", socket_path.display());
        Ok(RunningServer {
            server,
            ipc,
            started: Instant::now(),
            sound_works,
            pc_sound_goes_to_the_hmd,
            encodes_on_the_card,
            reads_vive_trackers,
            pairs_trackers: false,
        })
    }

    pub fn step(&mut self) {
        let now = self.now();
        match self.server.step(now) {
            Ok(()) => {}
            Err(ServerError::Net(error)) => println!("network error: {error:?}"),
            Err(ServerError::Video(error)) => println!("video error: {error:?}"),
            Err(ServerError::Audio(error)) => println!("sound error: {error:?}"),
        }
        let game_events = self.ipc.answer_requests(&self.server.tracking(now));
        if let Err(error) = self.server.handle_game_events(game_events, now) {
            println!("could not pass a game's vibration on: {error:?}");
        }
        if self.server.take_paired_hmds_changed() {
            self.save_paired_hmds();
        }
    }

    pub fn type_pin(&mut self, text: &str) -> bool {
        let Some(pin) = Pin::from_text(text) else {
            return false;
        };
        let now = self.now();
        if let Err(error) = self.server.type_pin(pin, now) {
            println!("could not answer the HMD that asked to pair: {error:?}");
        }
        true
    }

    pub fn allow_only_paired_hmds(&mut self, only_paired: bool) {
        self.server.require_pairing(only_paired);
        let marker = config_file(ONLY_PAIRED_HMDS_FILE);
        let saved = match only_paired {
            true => write_keys(&marker, &[]),
            false => fs::remove_file(&marker).or(Ok(())),
        };
        if let Err(error) = saved {
            println!("could not save that setting: {error}");
        }
    }

    /// Starts or stops pairing new Vive trackers. yume-lighthouse is started again for it, so
    /// the trackers are gone for a few seconds.
    pub fn pair_trackers(&mut self, wanted: bool) {
        if !self.reads_vive_trackers || wanted == self.pairs_trackers {
            return;
        }
        // The old program has to let go of the dongles before the new one can open them.
        self.server.use_trackers(Trackers::none());
        self.reads_vive_trackers = use_vive_trackers(&mut self.server, wanted);
        self.pairs_trackers = wanted && self.reads_vive_trackers;
        if self.pairs_trackers {
            println!("free dongles now pair with a tracker that asks");
        }
    }

    pub fn send_pc_sound_to_the_hmd(&mut self, wanted: bool) {
        self.server.send_pc_sound_to_the_hmd(wanted);
        self.pc_sound_goes_to_the_hmd = wanted;
        let marker = config_file(SOUND_STAYS_ON_THE_PC_FILE);
        let saved = match wanted {
            true => fs::remove_file(&marker).or(Ok(())),
            false => write_keys(&marker, &[]),
        };
        if let Err(error) = saved {
            println!("could not save that setting: {error}");
        }
    }

    pub fn forget_every_hmd(&mut self) {
        self.server.forget_every_hmd();
    }

    pub fn switch_plugin(&mut self, name: &str, on: bool) {
        let now = self.now();
        self.server.switch_plugin(name, on, now);
    }

    fn save_paired_hmds(&self) {
        let path = config_file(PAIRED_HMDS_FILE);
        if let Err(error) = write_keys(&path, self.server.paired_hmds()) {
            println!(
                "could not save the paired HMDs in {}: {error}",
                path.display()
            );
        }
    }

    pub fn report(&self) -> Report {
        let now = self.now();
        let tracking = self.server.tracking(now);
        Report {
            status: self.server.status(now),
            devices: self.server.device_status().cloned(),
            pairing: self.server.pairing_status(),
            left_hand_tracked: tracking.left.pose.is_some(),
            right_hand_tracked: tracking.right.pose.is_some(),
            trackers: tracking.trackers,
            plugins: self.server.plugin_statuses(now),
            menu_is_open: self.server.menu_is_open(),
            mic_is_muted: self.server.mic_is_muted(),
            games: self.ipc.client_count(),
            showing_a_game: self.server.is_showing_a_game(),
            sound_works: self.sound_works,
            pc_sound_goes_to_the_hmd: self.pc_sound_goes_to_the_hmd,
            encodes_on_the_card: self.encodes_on_the_card,
            reads_vive_trackers: self.reads_vive_trackers,
            pairs_trackers: self.pairs_trackers,
        }
    }

    fn now(&self) -> PcTime {
        PcTime::from_nanos(self.started.elapsed().as_nanos() as u64)
    }
}

fn use_sound_devices(server: &mut Server) -> bool {
    match SoundDevices::open() {
        Ok(sound_devices) => {
            println!("the HMD's mic is the microphone called yumeVR-microphone");
            server.use_sound_devices(sound_devices);
            true
        }
        Err(why) => {
            println!("there is no sound and no mic: {why}");
            false
        }
    }
}

fn show_games(server: &mut Server, software: bool) -> bool {
    let on_the_card = if software {
        Err(String::from("yume-server was started with \"software\""))
    } else {
        compositor_and_card_encoder()
    };
    match on_the_card {
        Ok((compositor, card_encoder)) => {
            println!(
                "games are encoded on the graphics card at {HMD_PICTURE_WIDTH}x{HMD_PICTURE_HEIGHT}"
            );
            server.show_games_on_the_card(compositor, card_encoder);
            return true;
        }
        Err(why) => println!("the graphics card's encoder is not used: {why}"),
    }
    let sent = (PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32);
    let bigger = |side: u32| side * DRAWN_EYE_HEIGHT / SENT_EYE_HEIGHT;
    let drawn = (bigger(sent.0), bigger(sent.1));
    match Compositor::squeezing(drawn, sent, squeeze_of_both_eyes()) {
        Ok(compositor) => {
            println!("games are encoded on the processor at {PICTURE_WIDTH}x{PICTURE_HEIGHT}");
            server.show_games_with(compositor);
        }
        Err(error) => println!("games will not be shown, because Vulkan did not start: {error:?}"),
    }
    false
}

/// Every picture for the HMD is squeezed the same way, and the HMD undoes it.
fn squeeze_of_both_eyes() -> Vec<EyeSqueeze> {
    let mut eyes = Vec::new();
    for eye in [Eye::Left, Eye::Right] {
        let (across, down) = squeeze_for(eye);
        let [a, b, c, d] = across.numbers();
        let [e, f, g, h] = down.numbers();
        eyes.push([a, b, c, d, e, f, g, h]);
    }
    eyes
}

fn compositor_and_card_encoder() -> Result<(Compositor, CardEncoder), String> {
    let drawn = (2 * DRAWN_EYE_WIDTH, DRAWN_EYE_HEIGHT);
    let sent = (HMD_PICTURE_WIDTH, HMD_PICTURE_HEIGHT);
    let compositor = match Compositor::squeezing(drawn, sent, squeeze_of_both_eyes()) {
        Ok(compositor) => compositor,
        Err(error) => return Err(format!("Vulkan did not start: {error:?}")),
    };
    let frame = match compositor.share_frame() {
        Ok(frame) => frame,
        Err(error) => return Err(format!("the frame could not be shared: {error:?}")),
    };
    let picture = CardPicture {
        width: frame.width,
        height: frame.height,
        vulkan_format: frame.vulkan_format,
        memory_size: frame.memory_size,
        memory_type: frame.memory_type,
        card: frame.card,
        file: frame.file,
    };
    match CardEncoder::for_card_picture(CARD_SETTINGS, picture) {
        Ok(card_encoder) => Ok((compositor, card_encoder)),
        Err(VideoError::NoCardEncoder(why)) => Err(why),
        Err(error) => Err(format!("{error:?}")),
    }
}

/// yume-lighthouse is looked for next to this program first, and then where the shell looks.
/// Says whether the program started.
fn use_vive_trackers(server: &mut Server, pairs: bool) -> bool {
    let beside_the_server = std::env::current_exe()
        .ok()
        .and_then(|server| Some(server.parent()?.join(LIGHTHOUSE_PROGRAM)));
    let program = match beside_the_server {
        Some(program) if program.exists() => program,
        _ => PathBuf::from(LIGHTHOUSE_PROGRAM),
    };
    let roles_file = config_file(TRACKER_ROLES_FILE);
    match Trackers::lighthouse(&program, &roles_file, pairs) {
        Ok(trackers) => {
            println!(
                "Vive trackers are read by {}, their roles are in {}",
                program.display(),
                roles_file.display()
            );
            server.use_trackers(trackers);
            true
        }
        Err(error) => {
            println!("no Vive trackers: could not start {LIGHTHOUSE_PROGRAM}: {error}");
            false
        }
    }
}
