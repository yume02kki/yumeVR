use crate::app::{Screen, Shown, Wish};
use crate::draw::{clickable, line_across, outline, text, text_ending_at, text_in_the_middle};
use crate::icons::{Icon, icon};
use crate::look;
use crate::server_thread::Command;
use eframe::egui::{Color32, Rect, Sense, Ui, pos2, vec2};
use std::net::UdpSocket;
use yume_common::TrackerRole;
use yume_net::DEFAULT_UDP_PORT;
use yume_server::Report;

const TITLE_BAR_HEIGHT: f32 = 44.0;
const HEADING_TOP: f32 = 46.0;
const LINE_Y: f32 = 122.0;
const MENU_ROW_HEIGHT: f32 = 36.0;
const MENU_WIDTH: f32 = 360.0;
const FOOTER_FROM_BOTTOM: f32 = 30.0;
const PIN_PLACES: usize = 4;
const PIN_BOX: f32 = 44.0;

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

pub fn background(ui: &Ui) {
    let whole = ui.max_rect();
    ui.painter().rect_filled(whole, 0.0, look::PAGE);
    outline(ui, whole.shrink(0.5), look::STRONG_LINE);
}

fn icon_button(ui: &Ui, which: Icon, left: f32, name: &str) -> bool {
    let area = Rect::from_min_size(pos2(left, 4.0), vec2(36.0, 36.0));
    let response = clickable(ui, area, name);
    if response.hovered() {
        ui.painter().rect_filled(area, 0.0, look::POINTED_AT);
    }
    icon(ui, which, area.center(), 18.0, look::SECOND_TEXT);
    response.clicked()
}

pub fn title_bar(ui: &Ui, menu_is_open: bool) -> Wish {
    let bar = Rect::from_min_size(pos2(44.0, 0.0), vec2(look::WIDTH - 124.0, TITLE_BAR_HEIGHT));
    let dragged = ui.interact(bar, ui.scope_id().with("title bar"), Sense::drag());
    text(
        ui,
        pos2(46.0, 13.0),
        "YUMEVR 0.1.0",
        look::semibold(13.0),
        look::SECOND_TEXT,
    );
    if icon_button(ui, Icon::Menu, 6.0, "menu") {
        return match menu_is_open {
            true => Wish::CloseMenu,
            false => Wish::OpenMenu,
        };
    }
    if icon_button(ui, Icon::Minimise, look::WIDTH - 78.0, "minimise") {
        return Wish::Minimise;
    }
    if icon_button(ui, Icon::Close, look::WIDTH - 42.0, "close") {
        return Wish::Exit;
    }
    if dragged.drag_started() {
        return Wish::DragWindow;
    }
    Wish::Nothing
}

fn heading(ui: &Ui, big: &str, small: &str) {
    text(
        ui,
        pos2(look::SIDE, HEADING_TOP),
        big,
        look::semibold(30.0),
        look::TEXT,
    );
    text(
        ui,
        pos2(look::SIDE, HEADING_TOP + 40.0),
        small,
        look::regular(17.0),
        look::SECOND_TEXT,
    );
    line_across(ui, LINE_Y, look::STRONG_LINE);
}

pub fn status(ui: &Ui, shown: &Shown, height: f32) -> Wish {
    if let Some(problem) = &shown.problem {
        heading(ui, "Could not start", "The server did not start");
        small_text(ui, LINE_Y + 14.0, problem);
        return Wish::Nothing;
    }
    let Some(report) = &shown.report else {
        heading(ui, "Starting", "One moment");
        return Wish::Nothing;
    };
    if report.pairing.waiting_for_a_pin {
        pair_headset(ui, shown, report);
        return Wish::Nothing;
    }
    if !report.status.hmd_connected {
        heading(ui, "Welcome", "Please connect your VR headset");
        small_text(
            ui,
            LINE_Y + 14.0,
            "Open yumeVR on your Quest and type this PC's address.",
        );
        text(
            ui,
            pos2(look::SIDE, LINE_Y + 40.0),
            &shown.pc_address,
            look::semibold(15.0),
            look::TEXT,
        );
        return Wish::Nothing;
    }
    heading(ui, "Ready", &connection_words(report));
    let wish = devices(ui, report);
    footer(ui, shown, report, height);
    wish
}

fn pair_headset(ui: &Ui, shown: &Shown, report: &Report) {
    heading(ui, "Pair headset", "Type the PIN shown in the headset");
    let typed: Vec<char> = shown.pin_typed.chars().collect();
    for place in 0..PIN_PLACES {
        let left = look::SIDE + place as f32 * (PIN_BOX + 10.0);
        let area = Rect::from_min_size(pos2(left, LINE_Y + 18.0), vec2(PIN_BOX, PIN_BOX));
        let is_next = place == typed.len();
        outline(
            ui,
            area,
            match is_next {
                true => look::BLUE,
                false => look::STRONG_LINE,
            },
        );
        if let Some(digit) = typed.get(place) {
            text_in_the_middle(
                ui,
                area.center(),
                &digit.to_string(),
                look::semibold(24.0),
                look::TEXT,
            );
        }
    }
    if report.pairing.wrong_tries > 0 {
        small_text(
            ui,
            LINE_Y + 30.0 + PIN_BOX,
            "That PIN was wrong. Type the PIN the headset shows now.",
        );
    }
}

fn connection_words(report: &Report) -> String {
    let name = match &report.devices {
        Some(devices) if !devices.name.is_empty() => devices.name.as_str(),
        _ => "Headset",
    };
    match report.status.clock_check {
        Some(clock_check) => {
            let millis = clock_check.round_trip_nanos as f64 / 1_000_000.0;
            format!("{name} · 90 Hz · {millis:.0} ms{}", sealed_words(report))
        }
        None => format!("{name} · 90 Hz{}", sealed_words(report)),
    }
}

fn sealed_words(report: &Report) -> &'static str {
    match report.pairing.sealed {
        true => " · encrypted",
        false => "",
    }
}

fn state_words(tracked: bool, battery: Option<u8>) -> String {
    match (tracked, battery) {
        (false, _) => String::from("off"),
        (true, Some(percent)) => format!("{percent}%"),
        (true, None) => String::from("on"),
    }
}

fn small_text(ui: &Ui, y: f32, words: &str) {
    let width = look::WIDTH - 2.0 * look::SIDE;
    let galley = ui.painter().layout(
        String::from(words),
        look::regular(13.0),
        look::SECOND_TEXT,
        width,
    );
    ui.painter()
        .galley(pos2(look::SIDE, y), galley, look::SECOND_TEXT);
}

fn devices(ui: &Ui, report: &Report) -> Wish {
    let head_tracked = report.status.head.is_some();
    let mut batteries = [None, None, None];
    if let Some(devices) = &report.devices {
        batteries = [
            devices.head_battery,
            devices.left_battery,
            devices.right_battery,
        ];
    }
    let mut all = vec![
        (Icon::Headset, "Headset", head_tracked, batteries[0]),
        (
            Icon::Controller,
            "Left",
            report.left_hand_tracked,
            batteries[1],
        ),
        (
            Icon::Controller,
            "Right",
            report.right_hand_tracked,
            batteries[2],
        ),
    ];
    let tracker_names = [
        (TrackerRole::Waist, "Waist"),
        (TrackerRole::LeftFoot, "L foot"),
        (TrackerRole::RightFoot, "R foot"),
    ];
    for (role, name) in tracker_names {
        if report.trackers.of(role).is_some() {
            all.push((Icon::Tracker, name, true, None));
        }
    }
    let top = LINE_Y + 16.0;
    let mut middle_x = look::SIDE + 24.0;
    for (which, name, tracked, battery) in all {
        let color = match tracked {
            true => look::DONE,
            false => look::MUTED_TEXT,
        };
        let state = state_words(tracked, battery);
        icon(ui, which, pos2(middle_x, top + 15.0), 30.0, color);
        text_in_the_middle(
            ui,
            pos2(middle_x, top + 42.0),
            name,
            look::regular(12.0),
            look::TEXT,
        );
        text_in_the_middle(
            ui,
            pos2(middle_x, top + 58.0),
            &state,
            look::semibold(11.0),
            look::SECOND_TEXT,
        );
        middle_x += 60.0;
    }
    let plus = Rect::from_min_size(
        pos2(look::WIDTH - look::SIDE - 36.0, top + 6.0),
        vec2(36.0, 36.0),
    );
    let response = clickable(ui, plus, "pair a tracker");
    if response.hovered() {
        ui.painter().rect_filled(plus, 0.0, look::POINTED_AT);
    }
    outline(ui, plus, look::STRONG_LINE);
    icon(ui, Icon::Plus, plus.center(), 18.0, look::SECOND_TEXT);
    match response.clicked() {
        true => Wish::Show(Screen::PairTracker),
        false => Wish::Nothing,
    }
}

fn footer(ui: &Ui, shown: &Shown, report: &Report, height: f32) {
    let y = height - FOOTER_FROM_BOTTOM;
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
    let mut x = look::SIDE;
    for words in [video, sound, mic] {
        let drawn = text(
            ui,
            pos2(x, y),
            words,
            look::regular(12.0),
            look::SECOND_TEXT,
        );
        x = drawn.right() + 14.0;
    }
    let (game, color) = match report.games {
        0 => (String::from("No game"), look::SECOND_TEXT),
        1 => (String::from("1 game running"), look::DONE),
        games => (format!("{games} games running"), look::DONE),
    };
    text_ending_at(
        ui,
        pos2(look::WIDTH - look::SIDE, y),
        &game,
        look::regular(12.0),
        color,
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

pub fn menu(ui: &Ui, shown: &Shown) -> Wish {
    let sound = match &shown.report {
        Some(report) if report.sound_works => "On",
        _ => "Off",
    };
    let video = match &shown.report {
        Some(report) if report.encodes_on_the_card => "Graphics card",
        _ => "Processor",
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
            words: "Pair tracker",
            hint: String::from("Vive"),
            wish: Some(Wish::Show(Screen::PairTracker)),
        },
        not_built("Room setup"),
        MenuRow {
            words: "Sound and mic",
            hint: String::from(sound),
            wish: None,
        },
        MenuRow {
            words: "Video",
            hint: String::from(video),
            wish: None,
        },
        MenuRow {
            words: "Only paired headsets",
            hint: String::from(match only_paired {
                true => "On",
                false => "Off",
            }),
            wish: Some(Wish::Tell(Command::AllowOnlyPairedHmds(!only_paired))),
        },
        MenuRow {
            words: "Forget paired headsets",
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
    let height = rows.len() as f32 * MENU_ROW_HEIGHT + 8.0;
    let area = Rect::from_min_size(pos2(8.0, 40.0), vec2(MENU_WIDTH, height));
    let _swallow_clicks = clickable(ui, area, "menu area");
    ui.painter().rect_filled(area, 0.0, look::MENU);
    outline(ui, area, look::STRONG_LINE);
    let mut wish = Wish::Nothing;
    let mut top = area.top() + 4.0;
    for row in rows {
        let row_area =
            Rect::from_min_size(pos2(area.left(), top), vec2(MENU_WIDTH, MENU_ROW_HEIGHT));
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
    let mut color: Color32 = match can_be_chosen {
        true => look::SECOND_TEXT,
        false => look::MUTED_TEXT,
    };
    if can_be_chosen && response.hovered() {
        ui.painter()
            .rect_filled(area.shrink2(vec2(1.0, 0.0)), 0.0, look::MENU_POINTED_AT);
        color = look::TEXT;
    }
    text(
        ui,
        pos2(area.left() + 16.0, area.top() + 9.0),
        row.words,
        look::regular(14.0),
        color,
    );
    text_ending_at(
        ui,
        pos2(area.right() - 16.0, area.top() + 10.0),
        &row.hint,
        look::regular(13.0),
        look::SECOND_TEXT,
    );
    match response.clicked() {
        true => row.wish,
        false => None,
    }
}

pub fn pair_tracker(ui: &Ui, height: f32) -> Wish {
    heading(ui, "Pair tracker", "Vive trackers are not supported yet");
    small_text(
        ui,
        LINE_Y + 14.0,
        "yumeVR can't talk to tracker dongles or base stations yet. \
         When it can, trackers will be paired here: hold the tracker's button \
         until its light blinks blue.",
    );
    icon(
        ui,
        Icon::Tracker,
        pos2(look::SIDE + 16.0, LINE_Y + 110.0),
        30.0,
        look::MUTED_TEXT,
    );
    text(
        ui,
        pos2(look::SIDE + 44.0, LINE_Y + 101.0),
        "No dongles found",
        look::regular(14.0),
        look::SECOND_TEXT,
    );
    let done = Rect::from_min_size(
        pos2(look::WIDTH - look::SIDE - 84.0, height - 54.0),
        vec2(84.0, 38.0),
    );
    let response = clickable(ui, done, "done");
    ui.painter().rect_filled(done, 0.0, look::BLUE);
    text_in_the_middle(
        ui,
        done.center(),
        "Done",
        look::semibold(14.0),
        look::INK_ON_BLUE,
    );
    match response.clicked() {
        true => Wish::Show(Screen::Status),
        false => Wish::Nothing,
    }
}
