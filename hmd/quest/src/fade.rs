//! A number that glides between 0 and 1, so nothing on the window jumps.

pub struct Fade {
    progress: f32,
    seconds: f32,
}

impl Fade {
    pub fn new(seconds: f32) -> Fade {
        Fade {
            progress: 0.0,
            seconds,
        }
    }

    pub fn restart(&mut self) {
        self.progress = 0.0;
    }

    /// Goes one frame closer to 1 while it is on, and back to 0 while it is off.
    pub fn update(&mut self, is_on: bool, frame_seconds: f32) {
        let step = frame_seconds / self.seconds;
        let direction = if is_on { 1.0 } else { -1.0 };
        self.progress = (self.progress + step * direction).clamp(0.0, 1.0);
    }

    /// Starts and stops gently.
    pub fn amount(&self) -> f32 {
        self.progress * self.progress * (3.0 - 2.0 * self.progress)
    }

    pub fn is_at_start(&self) -> bool {
        self.progress == 0.0
    }

    pub fn is_at_end(&self) -> bool {
        self.progress == 1.0
    }
}
