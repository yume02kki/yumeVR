//! The yumeVR window. It runs the server in a second thread and shows what the server reports.

mod app;
mod draw;
mod icons;
mod look;
mod screens;
mod server_thread;

use app::App;
use eframe::egui;
use yume_net::DEFAULT_UDP_PORT;
use yume_server::Setup;

fn main() {
    let setup = Setup {
        port: DEFAULT_UDP_PORT,
        only_paired_hmds: false,
        pretend_trackers: std::env::args().any(|argument| argument == "pretend-trackers"),
        vive_trackers: std::env::args().any(|argument| argument == "vive-trackers"),
        software: std::env::args().any(|argument| argument == "software"),
    };
    let shared = server_thread::start(setup);
    let viewport = egui::ViewportBuilder::default()
        .with_title("yumeVR")
        .with_inner_size([look::WIDTH, look::HEIGHT])
        .with_transparent(true)
        .with_decorations(false)
        .with_resizable(false);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let opened = eframe::run_native(
        "yumeVR",
        options,
        Box::new(|creation| {
            look::install_fonts(&creation.egui_ctx);
            Ok(Box::new(App::new(shared)))
        }),
    );
    if let Err(error) = opened {
        println!("could not open the window: {error}");
    }
}
