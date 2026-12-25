//! Android opens the app here. The README lists the other files in reading order.

mod controller_view;
mod controllers;
mod decoder;
mod drawing;
mod eye_screen;
mod fade;
mod game_picture;
mod game_screen;
mod grab;
mod graphics;
mod hmd;
mod menu;
mod model;
mod model_file;
mod movement;
mod pc;
mod pc_link;
mod ray;
mod room;
mod scene;
mod shader;
mod sound;
mod wifi;
mod window;
mod window_painter;

use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use game_picture::GamePicture;
use graphics::Graphics;
use hmd::{Hmd, HmdStatus};
use pc::Pc;
use scene::Scene;
use std::error::Error;
use std::time::Duration;

const WAIT_WHILE_HMD_IS_OFF: Duration = Duration::from_millis(100);

/// The app closes when this returns.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    match run(&app) {
        Ok(()) => println!("yume-quest closed"),
        Err(error) => eprintln!("yume-quest stopped: {error}"),
    }
}

fn run(app: &AndroidApp) -> Result<(), Box<dyn Error>> {
    // Kept until the app closes. Without it the app still runs, with a worse picture.
    let awake_wifi = wifi::keep_the_wifi_awake(app);
    match &awake_wifi {
        Ok(_) => println!("the Wi-Fi is kept awake"),
        Err(error) => println!("the Wi-Fi may nap between packets: {error}"),
    }
    let graphics = Graphics::new()?;
    let mut hmd = Hmd::connect(app, &graphics)?;
    let private_folder = app
        .internal_data_path()
        .ok_or("no folder for the app's files")?;
    let shared_folder = app
        .external_data_path()
        .ok_or("no shared folder for the app")?;
    let pc = Pc::new(&private_folder, &shared_folder, hmd.name.clone())?;
    let game = GamePicture::new(&graphics.gl, &hmd.session, graphics.display.as_ptr())?;
    let mut scene = Scene::new(&graphics.gl, &hmd, pc, game)?;

    loop {
        let status = hmd.update_status()?;
        let wait = match status {
            HmdStatus::Showing => Duration::ZERO,
            HmdStatus::Waiting => WAIT_WHILE_HMD_IS_OFF,
            HmdStatus::Closed => return Ok(()),
        };
        if android_wants_to_close(app, wait) {
            return Ok(());
        }
        if status == HmdStatus::Showing {
            let frame = hmd.start_frame()?;
            if !frame.eyes.is_empty() {
                scene.update(&graphics.gl, &hmd, &frame)?;
            }
            hmd.finish_frame(&graphics.gl, &frame, &scene)?;
        }
    }
}

fn android_wants_to_close(app: &AndroidApp, wait: Duration) -> bool {
    let mut closing = false;
    app.poll_events(Some(wait), |event| match event {
        PollEvent::Main(MainEvent::Destroy) => closing = true,
        PollEvent::Main(MainEvent::InputAvailable) => skip_android_input(app),
        _ => {}
    });
    closing
}

/// Android reports an app as frozen if it leaves input unread.
fn skip_android_input(app: &AndroidApp) {
    if let Ok(mut events) = app.input_events_iter() {
        while events.next(|_| InputStatus::Unhandled) {}
    }
}
