use crate::app::{Screen, Shown, Wish};
use crate::draw::{clickable, text, text_ending_at, text_in_the_middle};
use crate::icons::{Icon, icon};
use crate::look;
use crate::server_thread::Command;
use eframe::egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::net::UdpSocket;
use yume_common::TrackerRole;
use yume_net::DEFAULT_UDP_PORT;
use yume_server::{PluginState, Report};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE_FROM_PANEL_TOP: f32 = 46.0;
const LINE_UNDER_TITLE: f32 = 30.0;
const CONTENT_FROM_PANEL_TOP: f32 = 112.0;
const CORNER_BUTTON: f32 = 34.0;
const DEVICE_TILE_WIDTH: f32 = 62.0;
const DEVICE_TILE_HEIGHT: f32 = 86.0;
const DEVICE_TILE_GAP: f32 = 8.0;
const ROW_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 44.0;
const BUTTON_WIDTH: f32 = 190.0;
const BUTTON_HEIGHT: f32 = 40.0;
const PIN_PLACES: usize = 4;
const PIN_BOX_WIDTH: f32 = 56.0;
const PIN_BOX_HEIGHT: f32 = 68.0;
const PIN_BOX_GAP: f32 = 12.0;
const MENU_WIDTH: f32 = 350.0;
const MENU_ROW_HEIGHT: f32 = 28.0;
const PLUGIN_ROW_HEIGHT: f32 = 36.0;
const PLUGIN_ROW_GAP: f32 = 6.0;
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

fn panel() -> Rect {
    Rect::from_min_size(
        pos2(look::PANEL_SIDE, look::WINDOW_TOP),
        vec2(look::WIDTH - 2.0 * look::PANEL_SIDE, look::PANEL_HEIGHT),
    )
}

pub fn background(ui: &Ui) {
    let whole = Rect::from_min_size(pos2(0.0, 0.0), vec2(look::WIDTH, look::HEIGHT));
    let painter = ui.painter();
    painter.rect_filled(whole, look::WINDOW_RADIUS, look::WINDOW);
    painter.rect_stroke(
        whole,
        look::WINDOW_RADIUS,
        Stroke::new(1.0, look::WINDOW_EDGE),
        StrokeKind::Inside,
    );
    painter.rect_filled(panel(), 0.0, look::PANEL);
    let line = Rect::from_min_size(panel().min, vec2(panel().width(), look::PANEL_LINE));
    painter.rect_filled(line, 0.0, look::ACCENT);
}

fn moon(ui: &Ui, x: f32, y: f32) {
    let painter = ui.painter();
    painter.circle_filled(pos2(x, y), 9.0, look::ACCENT);
    painter.circle_filled(pos2(x + 4.5, y - 3.0), 7.5, look::WINDOW);
}

fn corner_button(ui: &Ui, which: Icon, left: f32, name: &str) -> bool {
    let top = (look::WINDOW_TOP - CORNER_BUTTON) / 2.0;
    let area = Rect::from_min_size(pos2(left, top), vec2(CORNER_BUTTON, CORNER_BUTTON));
    let response = clickable(ui, area, name);
    let color = match response.hovered() {
        true => look::TEXT,
        false => look::TEXT_CORNER,
    };
    if response.hovered() {
        ui.painter().rect_filled(area, 0.0, look::PANEL);
    }
    icon(ui, which, area.center(), 17.0, color);
    response.clicked()
}

pub fn window_top(ui: &Ui, menu_is_open: bool) -> Wish {
    let buttons_left = look::WIDTH - look::PANEL_SIDE - 3.0 * CORNER_BUTTON;
    let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(buttons_left, look::WINDOW_TOP));
    let dragged = ui.interact(bar, ui.scope_id().with("window top"), Sense::drag());
    let middle = look::WINDOW_TOP / 2.0;
    moon(ui, look::PANEL_SIDE + 9.0, middle);
    text(
        ui,
        pos2(look::PANEL_SIDE + 26.0, middle - 10.0),
        "yumeVR",
        look::bold(16.0),
        look::TEXT,
    );
    text_ending_at(
        ui,
        pos2(look::WIDTH - look::PANEL_SIDE, look::HEIGHT - 26.0),
        VERSION,
        look::regular(11.0),
        look::TEXT_VERSION,
    );
    if corner_button(ui, Icon::Menu, buttons_left, "menu") {
        return match menu_is_open {
            true => Wish::CloseMenu,
            false => Wish::OpenMenu,
        };
    }
    if corner_button(ui, Icon::Minimise, buttons_left + CORNER_BUTTON, "minimise") {
        return Wish::Minimise;
    }
    if corner_button(ui, Icon::Close, buttons_left + 2.0 * CORNER_BUTTON, "close") {
        return Wish::Exit;
    }
    if dragged.drag_started() {
        return Wish::DragWindow;
    }
    Wish::Nothing
}

fn heading(ui: &Ui, title: &str, line: &str) {
    let middle = panel().center().x;
    let title_y = panel().top() + TITLE_FROM_PANEL_TOP;
    text_in_the_middle(
        ui,
        pos2(middle, title_y),
        title,
        look::bold(26.0),
        look::TEXT,
    );
    text_in_the_middle(
        ui,
        pos2(middle, title_y + LINE_UNDER_TITLE),
        line,
        look::regular(14.0),
        look::TEXT_LINE,
    );
}

fn row(ui: &Ui, top: f32, words: &str) {
    let left = panel().center().x - ROW_WIDTH / 2.0;
    let area = Rect::from_min_size(pos2(left, top), vec2(ROW_WIDTH, ROW_HEIGHT));
    ui.painter().rect_filled(area, 0.0, look::TILE);
    text(
        ui,
        pos2(left + 16.0, top + 13.0),
        words,
        look::regular(15.0),
        look::TEXT,
    );
}

fn main_button(ui: &Ui, words: &str) -> bool {
    let left = panel().center().x - BUTTON_WIDTH / 2.0;
    let top = panel().bottom() - 22.0 - BUTTON_HEIGHT;
    let area = Rect::from_min_size(pos2(left, top), vec2(BUTTON_WIDTH, BUTTON_HEIGHT));
    let response = clickable(ui, area, words);
    let (fill, ink) = match response.hovered() {
        true => (look::ACCENT_LIT, look::INK_LIT),
        false => (look::ACCENT, look::INK),
    };
    ui.painter().rect_filled(area, 0.0, fill);
    text_in_the_middle(ui, area.center(), words, look::bold(15.0), ink);
    response.clicked()
}

pub fn status(ui: &Ui, shown: &Shown) -> Wish {
    if let Some(problem) = &shown.problem {
        heading(
            ui,
            "yumeVR could not start",
            "Check this, then start it again.",
        );
        row(ui, panel().top() + CONTENT_FROM_PANEL_TOP, problem);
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
    if !report.status.hmd_connected {
        heading(
            ui,
            "Connect your HMD",
            "Open yumeVR on your HMD and choose this PC.",
        );
        let top = panel().top() + CONTENT_FROM_PANEL_TOP;
        row(ui, top, &shown.pc_address);
        text_in_the_middle(
            ui,
            pos2(panel().center().x, top + ROW_HEIGHT + 20.0),
            "If this PC is not listed, type this address.",
            look::regular(13.0),
            look::TEXT_CAPTION,
        );
        return Wish::Nothing;
    }
    heading(ui, "Ready", &connection_words(report));
    let wish = devices(ui, report);
    whats_running(ui, shown, report);
    wish
}

fn pair_hmd(ui: &Ui, shown: &Shown, report: &Report) {
    heading(
        ui,
        "Type the PIN from your HMD",
        "You only do this the first time.",
    );
    let typed: Vec<char> = shown.pin_typed.chars().collect();
    let all_wide = PIN_PLACES as f32 * (PIN_BOX_WIDTH + PIN_BOX_GAP) - PIN_BOX_GAP;
    let first_left = panel().center().x - all_wide / 2.0;
    let top = panel().top() + CONTENT_FROM_PANEL_TOP;
    for place in 0..PIN_PLACES {
        let left = first_left + place as f32 * (PIN_BOX_WIDTH + PIN_BOX_GAP);
        let area = Rect::from_min_size(pos2(left, top), vec2(PIN_BOX_WIDTH, PIN_BOX_HEIGHT));
        ui.painter().rect_filled(area, 0.0, look::TILE);
        if place == typed.len() {
            ui.painter()
                .rect_stroke(area, 0.0, Stroke::new(2.0, look::TEXT), StrokeKind::Inside);
        }
        if let Some(digit) = typed.get(place) {
            text_in_the_middle(
                ui,
                area.center(),
                &digit.to_string(),
                look::bold(30.0),
                look::TEXT,
            );
        }
    }
    if report.pairing.wrong_tries > 0 {
        text_in_the_middle(
            ui,
            pos2(panel().center().x, top + PIN_BOX_HEIGHT + 26.0),
            "That PIN did not match. Type the PIN your HMD shows now.",
            look::regular(14.0),
            look::TEXT_STATUS,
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
    name: &'static str,
    state: String,
    icon_color: Color32,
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
    let from_the_hmd = [
        (Icon::Headset, "HMD", report.status.head.is_some()),
        (Icon::Controller, "Left", report.left_hand_tracked),
        (Icon::Controller, "Right", report.right_hand_tracked),
    ];
    let mut tiles = Vec::new();
    for (place, (icon, name, tracked)) in from_the_hmd.into_iter().enumerate() {
        tiles.push(DeviceTile {
            icon,
            name,
            state: state_words(tracked, batteries[place]),
            icon_color: match tracked {
                true => look::TEXT,
                false => look::TEXT_VERSION,
            },
        });
    }
    let tracker_names = [
        (TrackerRole::Waist, "Waist"),
        (TrackerRole::LeftFoot, "L foot"),
        (TrackerRole::RightFoot, "R foot"),
    ];
    for (role, name) in tracker_names {
        if report.trackers.of(role).is_some() {
            tiles.push(DeviceTile {
                icon: Icon::Tracker,
                name,
                state: String::from("on"),
                icon_color: look::TEXT,
            });
        }
    }
    tiles.push(DeviceTile {
        icon: Icon::Plus,
        name: "Tracker",
        state: String::from("pair"),
        icon_color: look::ICON_PLUS,
    });
    tiles
}

fn devices(ui: &Ui, report: &Report) -> Wish {
    let tiles = device_tiles(report);
    let all_wide = tiles.len() as f32 * (DEVICE_TILE_WIDTH + DEVICE_TILE_GAP) - DEVICE_TILE_GAP;
    let mut left = panel().center().x - all_wide / 2.0;
    let top = panel().top() + CONTENT_FROM_PANEL_TOP;
    let mut wish = Wish::Nothing;
    for tile in tiles {
        let area =
            Rect::from_min_size(pos2(left, top), vec2(DEVICE_TILE_WIDTH, DEVICE_TILE_HEIGHT));
        let can_be_pressed = matches!(tile.icon, Icon::Plus);
        let response = clickable(ui, area, tile.name);
        let fill = match can_be_pressed && response.hovered() {
            true => look::BUTTON_QUIET_LIT,
            false => look::TILE,
        };
        ui.painter().rect_filled(area, 0.0, fill);
        let middle = area.center().x;
        icon(
            ui,
            tile.icon,
            pos2(middle, top + 26.0),
            28.0,
            tile.icon_color,
        );
        text_in_the_middle(
            ui,
            pos2(middle, top + 54.0),
            tile.name,
            look::medium(12.0),
            look::TEXT_STATUS,
        );
        text_in_the_middle(
            ui,
            pos2(middle, top + 70.0),
            &tile.state,
            look::regular(11.0),
            look::TEXT_CAPTION,
        );
        if can_be_pressed && response.clicked() {
            wish = Wish::Show(Screen::PairTracker);
        }
        left += DEVICE_TILE_WIDTH + DEVICE_TILE_GAP;
    }
    wish
}

fn whats_running(ui: &Ui, shown: &Shown, report: &Report) {
    let video = match report.encodes_on_the_card {
        true => "Video on the graphics card",
        false => "Video on the processor",
    };
    let sound = match report.sound_works {
        true => "Sound on",
        false => "No sound",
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
    text_in_the_middle(
        ui,
        pos2(panel().center().x, panel().bottom() - 40.0),
        &format!("{video} · {sound} · {mic} · {game}"),
        look::regular(13.0),
        look::TEXT_LINE,
    );
}

struct MenuRow {
    words: &'static str,
    hint: String,
    wish: Option<Wish>,
}

fn not_built(words: &'static str) -> MenuRow {
    MenuRow {
        words,
        hint: String::from("Not built yet"),
        wish: None,
    }
}

fn on_or_off(on: bool) -> String {
    String::from(match on {
        true => "On",
        false => "Off",
    })
}

pub fn menu(ui: &Ui, shown: &Shown) -> Wish {
    let sound = matches!(&shown.report, Some(report) if report.sound_works);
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
            words: "Devices",
            hint: String::new(),
            wish: Some(Wish::Show(Screen::Status)),
        },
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
        not_built("Room setup"),
        MenuRow {
            words: "Sound and mic",
            hint: on_or_off(sound),
            wish: None,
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
        not_built("Use yumeVR for OpenXR games"),
        not_built("Use yumeVR for SteamVR games"),
        MenuRow {
            words: "Exit yumeVR",
            hint: String::new(),
            wish: Some(Wish::Exit),
        },
    ];
    let height = rows.len() as f32 * MENU_ROW_HEIGHT + 12.0;
    let left = look::WIDTH - look::PANEL_SIDE - MENU_WIDTH;
    let area = Rect::from_min_size(pos2(left, look::WINDOW_TOP - 6.0), vec2(MENU_WIDTH, height));
    let _swallow_clicks = clickable(ui, area, "menu area");
    ui.painter().rect_filled(area, 0.0, look::BUTTON_QUIET);
    let mut wish = Wish::Nothing;
    let mut top = area.top() + 6.0;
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
        true => (look::semibold(14.0), look::TEXT),
        false => (look::regular(14.0), look::TEXT_LINE),
    };
    text(
        ui,
        pos2(area.left() + 16.0, area.top() + 7.0),
        row.words,
        font,
        color,
    );
    text_ending_at(
        ui,
        pos2(area.right() - 16.0, area.top() + 8.0),
        &row.hint,
        look::regular(13.0),
        look::TEXT_STATUS,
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
    let mut top = panel().top() + CONTENT_FROM_PANEL_TOP - 8.0;
    let left = panel().center().x - ROW_WIDTH / 2.0;
    let listed = match &shown.report {
        Some(report) => report.plugins.as_slice(),
        None => &[],
    };
    if listed.is_empty() {
        text_in_the_middle(
            ui,
            pos2(panel().center().x, top + 30.0),
            "Put plugin programs in ~/.config/yumevr/plugins.",
            look::regular(13.0),
            look::TEXT_CAPTION,
        );
    }
    for plugin in listed.iter().take(MOST_PLUGINS_SHOWN) {
        let area = Rect::from_min_size(pos2(left, top), vec2(ROW_WIDTH, PLUGIN_ROW_HEIGHT));
        let response = clickable(ui, area, &plugin.name);
        let fill = match response.hovered() {
            true => look::BUTTON_QUIET_LIT,
            false => look::TILE,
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
            pos2(left + 16.0, top + 9.0),
            &plugin.name,
            look::semibold(14.0),
            look::TEXT,
        );
        text_ending_at(
            ui,
            pos2(area.right() - 16.0, top + 10.0),
            state,
            look::regular(13.0),
            look::TEXT_STATUS,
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

pub fn pair_tracker(ui: &Ui) -> Wish {
    heading(ui, "Pair a tracker", "Vive trackers are not supported yet.");
    let top = panel().top() + CONTENT_FROM_PANEL_TOP;
    row(ui, top, "No tracker dongle found");
    text_in_the_middle(
        ui,
        pos2(panel().center().x, top + ROW_HEIGHT + 20.0),
        "yumeVR can't talk to dongles or base stations yet.",
        look::regular(13.0),
        look::TEXT_CAPTION,
    );
    match main_button(ui, "Back to devices") {
        true => Wish::Show(Screen::Status),
        false => Wish::Nothing,
    }
}
