use crate::app::{Screen, Shown, Wish};
use crate::draw::{clickable, text, text_ending_at, text_in_the_middle};
use crate::icons::{Drawn, Icon, icon};
use crate::look;
use crate::server_thread::Command;
use eframe::egui::{Rect, Sense, Ui, pos2, vec2};
use std::net::UdpSocket;
use yume_net::DEFAULT_UDP_PORT;
use yume_server::{PluginState, Report};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BAR_BUTTON_WIDTH: f32 = 44.0;
const BAR_BUTTONS_FROM_RIGHT: f32 = 4.0;
const TITLE_FROM_BAR: f32 = 33.0;
const LINE_UNDER_TITLE: f32 = 23.0;
const CONTENT_FROM_BAR: f32 = 66.0;
const FOOT_FROM_BOTTOM: f32 = 23.0;
const DEVICE_TILE_WIDTH: f32 = 64.0;
const DEVICE_TILE_HEIGHT: f32 = 80.0;
const DEVICE_TILE_GAP: f32 = 8.0;
const DEVICE_TILES_FROM_BAR: f32 = 8.0;
const ROW_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 32.0;
const BUTTON_WIDTH: f32 = 160.0;
const BUTTON_HEIGHT: f32 = 30.0;
const PIN_PLACES: usize = 4;
const PIN_BOX_WIDTH: f32 = 48.0;
const PIN_BOX_HEIGHT: f32 = 56.0;
const PIN_BOX_GAP: f32 = 8.0;
const PIN_LINE: f32 = 2.0;
const MENU_WIDTH: f32 = 232.0;
const MENU_FROM_RIGHT: f32 = 92.0;
const MENU_ROW_HEIGHT: f32 = 28.0;
const MENU_EDGE: f32 = 4.0;
const PLUGIN_ROW_HEIGHT: f32 = 28.0;
const PLUGIN_ROW_GAP: f32 = 4.0;
const MOST_PLUGINS_SHOWN: usize = 3;

pub fn pc_address() -> String {
    let found = UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
        socket.connect("192.0.2.1:9")?;
        socket.local_addr()
    });
    match found {
        Ok(address) => format!("{}:{DEFAULT_UDP_PORT}", address.ip()),
        Err(_) => format!("this PC's address, port {DEFAULT_UDP_PORT}"),
    }
}

fn bar_bottom() -> f32 {
    look::TOP_LINE + look::TOP_BAR
}

fn middle() -> f32 {
    look::WIDTH / 2.0
}

pub fn background(ui: &Ui) {
    let whole = Rect::from_min_size(pos2(0.0, 0.0), vec2(look::WIDTH, look::HEIGHT));
    let line = Rect::from_min_size(pos2(0.0, 0.0), vec2(look::WIDTH, look::TOP_LINE));
    ui.painter().rect_filled(whole, 0.0, look::WINDOW);
    ui.painter().rect_filled(line, 0.0, look::ACCENT);
}

fn moon(ui: &Ui, x: f32, y: f32) {
    let painter = ui.painter();
    painter.circle_filled(pos2(x, y), 7.0, look::ACCENT);
    painter.circle_filled(pos2(x + 3.5, y - 2.5), 6.0, look::WINDOW);
}

fn bar_button(ui: &Ui, which: Icon, left: f32, name: &str, is_lit: bool) -> bool {
    let area = Rect::from_min_size(
        pos2(left, look::TOP_LINE),
        vec2(BAR_BUTTON_WIDTH, look::TOP_BAR),
    );
    let response = clickable(ui, area, name);
    let color = match response.hovered() {
        true => look::TEXT,
        false => look::TEXT_CAPTION,
    };
    if is_lit || response.hovered() {
        ui.painter().rect_filled(area, 0.0, look::BUTTON_QUIET);
    }
    icon(ui, which, Drawn::Outlined, area.center(), 20.0, color);
    response.clicked()
}

pub fn window_top(ui: &Ui, menu_is_open: bool) -> Wish {
    let buttons_left = look::WIDTH - BAR_BUTTONS_FROM_RIGHT - 3.0 * BAR_BUTTON_WIDTH;
    let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(buttons_left, bar_bottom()));
    let dragged = ui.interact(bar, ui.scope_id().with("window top"), Sense::drag());
    let bar_middle = look::TOP_LINE + look::TOP_BAR / 2.0;
    moon(ui, look::SIDE + 8.0, bar_middle);
    let name = text(
        ui,
        pos2(look::SIDE + 22.0, bar_middle - 9.0),
        "yumeVR",
        look::bold(14.0),
        look::TEXT,
    );
    text(
        ui,
        pos2(name.right() + 8.0, bar_middle - 6.0),
        VERSION,
        look::regular(11.0),
        look::TEXT_LINE,
    );
    if bar_button(ui, Icon::Menu, buttons_left, "menu", menu_is_open) {
        return match menu_is_open {
            true => Wish::CloseMenu,
            false => Wish::OpenMenu,
        };
    }
    let minimise_left = buttons_left + BAR_BUTTON_WIDTH;
    if bar_button(ui, Icon::Minimise, minimise_left, "minimise", false) {
        return Wish::Minimise;
    }
    let close_left = buttons_left + 2.0 * BAR_BUTTON_WIDTH;
    if bar_button(ui, Icon::Close, close_left, "close", false) {
        return Wish::Exit;
    }
    if dragged.drag_started() {
        return Wish::DragWindow;
    }
    Wish::Nothing
}

fn title_and_line(ui: &Ui, title_y: f32, title: &str, line: &str) {
    text_in_the_middle(
        ui,
        pos2(middle(), title_y),
        title,
        look::bold(18.0),
        look::TEXT,
    );
    text_in_the_middle(
        ui,
        pos2(middle(), title_y + LINE_UNDER_TITLE),
        line,
        look::regular(12.0),
        look::TEXT_CAPTION,
    );
}

fn foot(ui: &Ui, words: &str) {
    text_in_the_middle(
        ui,
        pos2(middle(), look::HEIGHT - FOOT_FROM_BOTTOM),
        words,
        look::regular(11.0),
        look::TEXT_LINE,
    );
}

fn heading(ui: &Ui, title: &str, line: &str) {
    title_and_line(ui, bar_bottom() + TITLE_FROM_BAR, title, line);
}

fn row(ui: &Ui, top: f32, words: &str) {
    let left = middle() - ROW_WIDTH / 2.0;
    let area = Rect::from_min_size(pos2(left, top), vec2(ROW_WIDTH, ROW_HEIGHT));
    ui.painter().rect_filled(area, 0.0, look::PANEL);
    text(
        ui,
        pos2(left + 12.0, top + 8.0),
        words,
        look::regular(13.0),
        look::TEXT,
    );
}

fn main_button(ui: &Ui, words: &str) -> bool {
    let left = middle() - BUTTON_WIDTH / 2.0;
    let top = look::HEIGHT - 16.0 - BUTTON_HEIGHT;
    let area = Rect::from_min_size(pos2(left, top), vec2(BUTTON_WIDTH, BUTTON_HEIGHT));
    let response = clickable(ui, area, words);
    let (fill, ink) = match response.hovered() {
        true => (look::ACCENT_LIT, look::INK_LIT),
        false => (look::ACCENT, look::INK),
    };
    ui.painter().rect_filled(area, 0.0, fill);
    text_in_the_middle(ui, area.center(), words, look::bold(13.0), ink);
    response.clicked()
}

pub fn status(ui: &Ui, shown: &Shown) -> Wish {
    if let Some(problem) = &shown.problem {
        heading(
            ui,
            "yumeVR could not start",
            "Check this, then start it again.",
        );
        row(ui, bar_bottom() + CONTENT_FROM_BAR, problem);
        return Wish::Nothing;
    }
    let Some(report) = &shown.report else {
        heading(ui, "Starting", "One moment.");
        return Wish::Nothing;
    };
    if report.pairing.waiting_for_a_pin {
        pair_hmd(ui, shown, report);
        return Wish::Nothing;
    }
    devices(ui, report);
    let title_y = bar_bottom() + DEVICE_TILES_FROM_BAR + DEVICE_TILE_HEIGHT + 25.0;
    if !report.status.hmd_connected {
        title_and_line(
            ui,
            title_y,
            "Connect your HMD",
            "Open yumeVR on your HMD and choose this PC.",
        );
        let address = &shown.pc_address;
        foot(
            ui,
            &format!("If this PC is not listed, type this address: {address}"),
        );
        return Wish::Nothing;
    }
    title_and_line(ui, title_y, "Ready", &connection_words(report));
    foot(ui, &whats_running(shown, report));
    Wish::Nothing
}

fn pair_hmd(ui: &Ui, shown: &Shown, report: &Report) {
    heading(
        ui,
        "Type the PIN from your HMD",
        "You only do this the first time.",
    );
    let typed: Vec<char> = shown.pin_typed.chars().collect();
    let all_wide = PIN_PLACES as f32 * (PIN_BOX_WIDTH + PIN_BOX_GAP) - PIN_BOX_GAP;
    let first_left = middle() - all_wide / 2.0;
    let top = bar_bottom() + CONTENT_FROM_BAR + 16.0;
    for place in 0..PIN_PLACES {
        let left = first_left + place as f32 * (PIN_BOX_WIDTH + PIN_BOX_GAP);
        let area = Rect::from_min_size(pos2(left, top), vec2(PIN_BOX_WIDTH, PIN_BOX_HEIGHT));
        ui.painter().rect_filled(area, 0.0, look::PANEL);
        if place == typed.len() {
            let line_top = pos2(left, area.bottom() - PIN_LINE);
            let line = Rect::from_min_size(line_top, vec2(PIN_BOX_WIDTH, PIN_LINE));
            ui.painter().rect_filled(line, 0.0, look::ACCENT);
        }
        if let Some(digit) = typed.get(place) {
            text_in_the_middle(
                ui,
                area.center(),
                &digit.to_string(),
                look::bold(28.0),
                look::TEXT,
            );
        }
    }
    if report.pairing.wrong_tries > 0 {
        foot(
            ui,
            "That PIN did not match. Type the PIN your HMD shows now.",
        );
    }
}

fn connection_words(report: &Report) -> String {
    let name = match &report.devices {
        Some(devices) if !devices.name.is_empty() => devices.name.as_str(),
        _ => "HMD",
    };
    let mut words = format!("{name} · 90 Hz");
    if let Some(clock_check) = report.status.clock_check {
        let millis = clock_check.round_trip_nanos as f64 / 1_000_000.0;
        words += &format!(" · {millis:.0} ms");
    }
    if report.pairing.sealed {
        words += " · encrypted";
    }
    words
}

fn state_words(tracked: bool, battery: Option<u8>) -> String {
    match (tracked, battery) {
        (false, _) => String::from("off"),
        (true, Some(percent)) => format!("{percent}%"),
        (true, None) => String::from("on"),
    }
}

struct DeviceTile {
    icon: Icon,
    tracked: bool,
    battery: Option<u8>,
}

fn device_tiles(report: &Report) -> Vec<DeviceTile> {
    let mut batteries = [None, None, None];
    if let Some(devices) = &report.devices {
        batteries = [
            devices.head_battery,
            devices.left_battery,
            devices.right_battery,
        ];
    }
    let mut tiles = vec![
        DeviceTile {
            icon: Icon::Hmd,
            tracked: report.status.head.is_some(),
            battery: batteries[0],
        },
        DeviceTile {
            icon: Icon::Controller,
            tracked: report.left_hand_tracked,
            battery: batteries[1],
        },
        DeviceTile {
            icon: Icon::Controller,
            tracked: report.right_hand_tracked,
            battery: batteries[2],
        },
    ];
    for _ in 0..report.trackers.count() {
        tiles.push(DeviceTile {
            icon: Icon::Tracker,
            tracked: true,
            battery: None,
        });
    }
    tiles
}

fn devices(ui: &Ui, report: &Report) {
    let tiles = device_tiles(report);
    let all_wide = tiles.len() as f32 * (DEVICE_TILE_WIDTH + DEVICE_TILE_GAP) - DEVICE_TILE_GAP;
    let mut left = middle() - all_wide / 2.0;
    let top = bar_bottom() + DEVICE_TILES_FROM_BAR;
    for tile in tiles {
        let area =
            Rect::from_min_size(pos2(left, top), vec2(DEVICE_TILE_WIDTH, DEVICE_TILE_HEIGHT));
        ui.painter().rect_filled(area, 0.0, look::PANEL);
        let (drawn, color) = match tile.tracked {
            true => (Drawn::Filled, look::TEXT),
            false => (Drawn::Outlined, look::TEXT_VERSION),
        };
        let tile_middle = area.center().x;
        icon(
            ui,
            tile.icon,
            drawn,
            pos2(tile_middle, top + 30.0),
            32.0,
            color,
        );
        text_in_the_middle(
            ui,
            pos2(tile_middle, top + 62.0),
            &state_words(tile.tracked, tile.battery),
            look::medium(12.0),
            look::TEXT_CAPTION,
        );
        left += DEVICE_TILE_WIDTH + DEVICE_TILE_GAP;
    }
}

fn whats_running(shown: &Shown, report: &Report) -> String {
    let video = match report.encodes_on_the_card {
        true => "Video on the graphics card",
        false => "Video on the processor",
    };
    let sound = match (report.sound_works, report.pc_sound_goes_to_the_hmd) {
        (false, _) => "No sound",
        (true, true) => "Sound in the HMD",
        (true, false) => "Sound on the PC",
    };
    let mic = match shown.mic_is_heard {
        true => "Mic on",
        false => "Mic muted",
    };
    let game = match report.games {
        0 => String::from("No game"),
        1 => String::from("1 game running"),
        games => format!("{games} games running"),
    };
    format!("{video} · {sound} · {mic} · {game}")
}

struct MenuRow {
    words: &'static str,
    hint: String,
    wish: Option<Wish>,
}

fn on_or_off(on: bool) -> String {
    String::from(match on {
        true => "On",
        false => "Off",
    })
}

pub fn menu(ui: &Ui, shown: &Shown) -> Wish {
    let sound_to_the_hmd = match &shown.report {
        Some(report) => report.sound_works && report.pc_sound_goes_to_the_hmd,
        None => false,
    };
    let video = match &shown.report {
        Some(report) if report.encodes_on_the_card => "Graphics card",
        _ => "Processor",
    };
    let plugins_running = match &shown.report {
        Some(report) => {
            let running =
                |plugin: &&yume_server::PluginStatus| plugin.state == PluginState::Running;
            report.plugins.iter().filter(running).count()
        }
        None => 0,
    };
    let (only_paired, paired_hmds) = match &shown.report {
        Some(report) => (report.pairing.required, report.pairing.paired_hmds),
        None => (false, 0),
    };
    let rows = [
        MenuRow {
            words: "Pair a tracker",
            hint: String::from("Vive"),
            wish: Some(Wish::Show(Screen::PairTracker)),
        },
        MenuRow {
            words: "Plugins",
            hint: format!("{plugins_running} running"),
            wish: Some(Wish::Show(Screen::Plugins)),
        },
        MenuRow {
            words: "PC sound in the HMD",
            hint: on_or_off(sound_to_the_hmd),
            wish: Some(Wish::Tell(Command::SendPcSoundToTheHmd(!sound_to_the_hmd))),
        },
        MenuRow {
            words: "Video",
            hint: String::from(video),
            wish: None,
        },
        MenuRow {
            words: "Only paired HMDs",
            hint: on_or_off(only_paired),
            wish: Some(Wish::Tell(Command::AllowOnlyPairedHmds(!only_paired))),
        },
        MenuRow {
            words: "Forget paired HMDs",
            hint: format!("{paired_hmds} paired"),
            wish: match paired_hmds {
                0 => None,
                _ => Some(Wish::Tell(Command::ForgetEveryHmd)),
            },
        },
        MenuRow {
            words: "Exit yumeVR",
            hint: String::new(),
            wish: Some(Wish::Exit),
        },
    ];
    let height = rows.len() as f32 * MENU_ROW_HEIGHT + 2.0 * MENU_EDGE;
    let left = look::WIDTH - MENU_FROM_RIGHT - MENU_WIDTH;
    let area = Rect::from_min_size(pos2(left, bar_bottom()), vec2(MENU_WIDTH, height));
    let _swallow_clicks = clickable(ui, area, "menu area");
    ui.painter().rect_filled(area, 0.0, look::BUTTON_QUIET);
    let mut wish = Wish::Nothing;
    let mut top = area.top() + MENU_EDGE;
    for row in rows {
        let row_area = Rect::from_min_size(pos2(left, top), vec2(MENU_WIDTH, MENU_ROW_HEIGHT));
        if let Some(chosen) = menu_row(ui, row_area, row) {
            wish = chosen;
        }
        top += MENU_ROW_HEIGHT;
    }
    wish
}

fn menu_row(ui: &Ui, area: Rect, row: MenuRow) -> Option<Wish> {
    let can_be_chosen = row.wish.is_some();
    let response = clickable(ui, area, row.words);
    if can_be_chosen && response.hovered() {
        ui.painter().rect_filled(area, 0.0, look::BUTTON_QUIET_LIT);
    }
    let (font, color) = match can_be_chosen {
        true => (look::medium(12.0), look::TEXT),
        false => (look::regular(12.0), look::TEXT_CAPTION),
    };
    text(
        ui,
        pos2(area.left() + 12.0, area.top() + 7.0),
        row.words,
        font,
        color,
    );
    text_ending_at(
        ui,
        pos2(area.right() - 12.0, area.top() + 8.0),
        &row.hint,
        look::regular(11.0),
        look::TEXT_CAPTION,
    );
    match response.clicked() {
        true => row.wish,
        false => None,
    }
}

pub fn plugins(ui: &Ui, shown: &Shown) -> Wish {
    heading(
        ui,
        "Plugins",
        "Small tools that change where you and your devices are.",
    );
    let mut wish = Wish::Nothing;
    let mut top = bar_bottom() + CONTENT_FROM_BAR;
    let left = middle() - ROW_WIDTH / 2.0;
    let listed = match &shown.report {
        Some(report) => report.plugins.as_slice(),
        None => &[],
    };
    if listed.is_empty() {
        text_in_the_middle(
            ui,
            pos2(middle(), top + 30.0),
            "Put plugin programs in ~/.config/yumevr/plugins.",
            look::regular(12.0),
            look::TEXT_CAPTION,
        );
    }
    for plugin in listed.iter().take(MOST_PLUGINS_SHOWN) {
        let area = Rect::from_min_size(pos2(left, top), vec2(ROW_WIDTH, PLUGIN_ROW_HEIGHT));
        let response = clickable(ui, area, &plugin.name);
        let fill = match response.hovered() {
            true => look::BUTTON_QUIET,
            false => look::PANEL,
        };
        ui.painter().rect_filled(area, 0.0, fill);
        let (state, is_on) = match plugin.state {
            PluginState::Running => ("On", true),
            PluginState::Off => ("Off", false),
            PluginState::NotAnswering => ("Not answering", true),
            PluginState::Stopped => ("Stopped", false),
        };
        text(
            ui,
            pos2(left + 12.0, top + 7.0),
            &plugin.name,
            look::medium(12.0),
            look::TEXT,
        );
        text_ending_at(
            ui,
            pos2(area.right() - 12.0, top + 8.0),
            state,
            look::regular(11.0),
            look::TEXT_CAPTION,
        );
        if response.clicked() {
            wish = Wish::Tell(Command::SwitchPlugin(plugin.name.clone(), !is_on));
        }
        top += PLUGIN_ROW_HEIGHT + PLUGIN_ROW_GAP;
    }
    if main_button(ui, "Back to devices") {
        wish = Wish::Show(Screen::Status);
    }
    wish
}

/// A row to click that starts or stops pairing.
fn pairing_switch(ui: &Ui, top: f32, is_pairing: bool) -> bool {
    let left = middle() - ROW_WIDTH / 2.0;
    let area = Rect::from_min_size(pos2(left, top), vec2(ROW_WIDTH, ROW_HEIGHT));
    let response = clickable(ui, area, "pairing");
    let fill = match response.hovered() {
        true => look::BUTTON_QUIET_LIT,
        false => look::PANEL,
    };
    let words = match is_pairing {
        true => "Looking for a tracker… click to stop",
        false => "Start pairing",
    };
    ui.painter().rect_filled(area, 0.0, fill);
    text_in_the_middle(ui, area.center(), words, look::regular(13.0), look::TEXT);
    response.clicked()
}

pub fn pair_tracker(ui: &Ui, shown: &Shown) -> Wish {
    let (reads_trackers, is_pairing, tracked) = match &shown.report {
        Some(report) => (
            report.reads_vive_trackers,
            report.pairs_trackers,
            report.trackers.count(),
        ),
        None => (false, false, 0),
    };
    let line = match reads_trackers {
        true => format!("{tracked} of 3 trackers are tracked."),
        false => String::from("Vive trackers are not read: yume-lighthouse is missing."),
    };
    heading(ui, "Pair a tracker", &line);
    let top = bar_bottom() + CONTENT_FROM_BAR;
    let mut wish = Wish::Nothing;
    if reads_trackers && pairing_switch(ui, top, is_pairing) {
        wish = Wish::Tell(Command::PairTrackers(!is_pairing));
    }
    let steps = [
        "Plug in a dongle for every tracker. Hold the tracker's button",
        "until its light blinks blue. It turns green when it is paired.",
    ];
    for (place, step) in steps.iter().enumerate() {
        text_in_the_middle(
            ui,
            pos2(middle(), top + ROW_HEIGHT + 16.0 + place as f32 * 16.0),
            step,
            look::regular(12.0),
            look::TEXT_CAPTION,
        );
    }
    if main_button(ui, "Back to devices") {
        wish = Wish::Show(Screen::Status);
    }
    wish
}
