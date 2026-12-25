use openxr_sys as xr;

pub const REFRESH_RATE: i64 = 90;
pub const FRAME_PERIOD_NANOS: i64 = 1_000_000_000 / REFRESH_RATE;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTiming {
    pub wake_at_nanos: i64,
    pub display_at_nanos: i64,
}

#[derive(Debug, PartialEq)]
pub enum Begun {
    Fresh,
    DiscardedPrevious,
}

#[derive(Default)]
pub struct Frames {
    previous_wake_nanos: Option<i64>,
    waited: bool,
    begun: bool,
}

impl Frames {
    pub fn wait(&mut self, now_nanos: i64) -> FrameTiming {
        let wake_at_nanos = match self.previous_wake_nanos {
            Some(previous) => now_nanos.max(previous + FRAME_PERIOD_NANOS),
            None => now_nanos,
        };
        self.previous_wake_nanos = Some(wake_at_nanos);
        self.waited = true;
        FrameTiming {
            wake_at_nanos,
            display_at_nanos: wake_at_nanos + FRAME_PERIOD_NANOS,
        }
    }

    pub fn begin(&mut self) -> Result<Begun, xr::Result> {
        if !self.waited {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        }
        self.waited = false;
        let previous_was_left_open = self.begun;
        self.begun = true;
        if previous_was_left_open {
            Ok(Begun::DiscardedPrevious)
        } else {
            Ok(Begun::Fresh)
        }
    }

    pub fn end(&mut self) -> Result<(), xr::Result> {
        if !self.begun {
            return Err(xr::Result::ERROR_CALL_ORDER_INVALID);
        }
        self.begun = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 5_000_000_000;
    const ONE_MILLISECOND: i64 = 1_000_000;

    #[test]
    fn the_period_matches_the_refresh_rate() {
        assert_eq!(FRAME_PERIOD_NANOS, 11_111_111);
    }

    #[test]
    fn the_first_frame_starts_right_away() {
        let mut frames = Frames::default();

        let timing = frames.wait(START);

        assert_eq!(timing.wake_at_nanos, START);
        assert_eq!(timing.display_at_nanos, START + FRAME_PERIOD_NANOS);
    }

    #[test]
    fn a_fast_game_is_held_to_one_frame_per_period() {
        let mut frames = Frames::default();
        frames.wait(START);

        let second = frames.wait(START + ONE_MILLISECOND);
        let third = frames.wait(second.wake_at_nanos + ONE_MILLISECOND);

        assert_eq!(second.wake_at_nanos, START + FRAME_PERIOD_NANOS);
        assert_eq!(third.wake_at_nanos, START + 2 * FRAME_PERIOD_NANOS);
    }

    #[test]
    fn a_slow_game_is_not_made_to_wait() {
        let mut frames = Frames::default();
        frames.wait(START);
        let late = START + 3 * FRAME_PERIOD_NANOS;

        let second = frames.wait(late);

        assert_eq!(second.wake_at_nanos, late);
    }

    #[test]
    fn a_slow_frame_does_not_let_the_next_ones_come_early() {
        let mut frames = Frames::default();
        frames.wait(START);
        let late = START + 3 * FRAME_PERIOD_NANOS;
        frames.wait(late);

        let third = frames.wait(late + ONE_MILLISECOND);

        assert_eq!(third.wake_at_nanos, late + FRAME_PERIOD_NANOS);
    }

    #[test]
    fn display_times_always_go_up() {
        let mut frames = Frames::default();
        let mut now = START;
        let mut previous_display = 0;

        for step in 0..100 {
            let timing = frames.wait(now);
            assert!(timing.display_at_nanos > previous_display);
            previous_display = timing.display_at_nanos;
            now = timing.wake_at_nanos + (step % 5) * 7 * ONE_MILLISECOND;
        }
    }

    #[test]
    fn ninety_frames_take_one_second() {
        let mut frames = Frames::default();
        let mut timing = frames.wait(START);

        for _ in 0..REFRESH_RATE {
            timing = frames.wait(timing.wake_at_nanos);
        }

        let taken = timing.wake_at_nanos - START;
        assert_eq!(taken, REFRESH_RATE * FRAME_PERIOD_NANOS);
        assert!((1_000_000_000 - taken).abs() < 100);
    }

    #[test]
    fn a_frame_is_waited_for_then_begun_then_ended() {
        let mut frames = Frames::default();

        frames.wait(START);

        assert_eq!(frames.begin(), Ok(Begun::Fresh));
        assert_eq!(frames.end(), Ok(()));
    }

    #[test]
    fn a_frame_cannot_begin_without_a_wait() {
        let mut frames = Frames::default();

        assert_eq!(frames.begin(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));

        frames.wait(START);
        frames.begin().unwrap();

        assert_eq!(frames.begin(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));
    }

    #[test]
    fn a_frame_cannot_end_without_a_begin() {
        let mut frames = Frames::default();
        frames.wait(START);

        assert_eq!(frames.end(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));

        frames.begin().unwrap();
        frames.end().unwrap();

        assert_eq!(frames.end(), Err(xr::Result::ERROR_CALL_ORDER_INVALID));
    }

    #[test]
    fn beginning_again_before_ending_discards_the_open_frame() {
        let mut frames = Frames::default();
        frames.wait(START);
        frames.begin().unwrap();
        frames.wait(START + FRAME_PERIOD_NANOS);

        assert_eq!(frames.begin(), Ok(Begun::DiscardedPrevious));
        assert_eq!(frames.end(), Ok(()));
    }
}
