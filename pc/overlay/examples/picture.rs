//! Saves the menu as a picture, to look at it without an HMD:
//! cargo run -p yume-overlay --example picture menu.ppm [plugins] [calibrator]

use std::fs;
use yume_common::{ControllerState, Pose};
use yume_overlay::{Facts, Hands, Overlay, PluginPage};

fn facts() -> Facts {
    Facts {
        time: String::from("21:04"),
        head_battery: Some(82),
        left_battery: Some(64),
        right_battery: None,
        round_trip_millis: Some(3),
        mic_is_muted: false,
        a_game_is_running: true,
        plugins: vec![
            PluginPage {
                name: String::from("playspace-mover"),
                lines: vec![String::from("Press the right stick in and move your hand.")],
                buttons: vec![String::from("Reset")],
            },
            calibrator(),
        ],
    }
}

fn calibrator() -> PluginPage {
    let lines = [
        "Wave them around together and turn them every way. 43%",
        "Source Left: tracked. Tracker 1: tracked.",
    ];
    let buttons = [
        "Source: Left",
        "Tracker: 1",
        "Continuous: Off",
        "Stop",
        "Clear",
    ];
    PluginPage {
        name: String::from("space-calibrator"),
        lines: lines.map(String::from).to_vec(),
        buttons: buttons.map(String::from).to_vec(),
    }
}

fn hands(menu_button: bool) -> Hands {
    let mut left_input = ControllerState::RELEASED;
    left_input.menu_button = menu_button;
    Hands {
        head: Some(Pose::IDENTITY),
        left: None,
        right: None,
        left_input,
        right_input: ControllerState::RELEASED,
    }
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        return println!("usage: picture menu.ppm [plugins] [calibrator]");
    };
    let mut overlay = Overlay::new();
    overlay.step(&hands(true), facts());
    if std::env::args().any(|argument| argument == "plugins") {
        overlay.show_plugins();
    }
    if std::env::args().any(|argument| argument == "calibrator") {
        overlay.show_plugin(1);
    }
    let Some(canvas) = overlay.take_new_picture() else {
        return println!("the menu did not open");
    };
    let mut file = format!("P6\n{} {}\n255\n", canvas.width, canvas.height).into_bytes();
    for pixel in canvas.rgba.as_chunks::<4>().0 {
        let shown = pixel[3] as u32;
        for color in &pixel[0..3] {
            file.push((*color as u32 * shown / 255) as u8);
        }
    }
    match fs::write(&path, file) {
        Ok(()) => println!("saved {path}"),
        Err(error) => println!("could not save {path}: {error}"),
    }
}
