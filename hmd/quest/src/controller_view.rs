//! Shows a controller in your hand, with the 3D model that the Quest itself has of it.

use crate::hmd::Hmd;
use crate::model::Model;
use crate::model_file::ModelFile;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const WAIT_BEFORE_ASKING_AGAIN: Duration = Duration::from_secs(1);

pub enum ControllerView {
    /// The Quest has no model until the controller is on.
    Asking {
        last_time: Option<Instant>,
    },
    /// Unpacking the model takes a moment, so another thread does it.
    Reading(JoinHandle<Result<ModelFile, String>>),
    Ready(Model),
    /// Without a model you only see the ray.
    Missing,
}

impl ControllerView {
    pub fn new() -> ControllerView {
        ControllerView::Asking { last_time: None }
    }

    pub fn update(&mut self, gl: &glow::Context, hmd: &Hmd, hand: usize) {
        let next = match self {
            ControllerView::Asking { last_time } => {
                if last_time.is_some_and(|time| time.elapsed() < WAIT_BEFORE_ASKING_AGAIN) {
                    return;
                }
                ask(hmd, hand)
            }
            ControllerView::Reading(thread) if thread.is_finished() => {
                let ControllerView::Reading(thread) =
                    std::mem::replace(self, ControllerView::Missing)
                else {
                    return;
                };
                finish(gl, thread)
            }
            _ => return,
        };
        *self = next.unwrap_or_else(|error| {
            eprintln!("no controller model: {error}");
            ControllerView::Missing
        });
    }
}

fn ask(hmd: &Hmd, hand: usize) -> Result<ControllerView, String> {
    let bytes = hmd
        .controller_model(hand)
        .map_err(|error| error.to_string())?;
    Ok(match bytes {
        Some(bytes) => ControllerView::Reading(thread::spawn(move || {
            ModelFile::read(&bytes).map_err(|error| error.to_string())
        })),
        None => ControllerView::Asking {
            last_time: Some(Instant::now()),
        },
    })
}

fn finish(
    gl: &glow::Context,
    thread: JoinHandle<Result<ModelFile, String>>,
) -> Result<ControllerView, String> {
    let file = thread.join().map_err(|_| "reading it failed")??;
    Ok(ControllerView::Ready(Model::new(gl, &file)?))
}
