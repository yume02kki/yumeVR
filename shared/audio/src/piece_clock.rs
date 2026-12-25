const NANOS_PER_PIECE: u64 = 10_000_000;
const MOST_PIECES_AT_ONCE: u64 = 5;

#[derive(Default)]
pub struct PieceClock {
    started_nanos: Option<u64>,
    pieces_given: u64,
}

impl PieceClock {
    pub fn pieces_due(&mut self, now_nanos: u64) -> u32 {
        let started = *self.started_nanos.get_or_insert(now_nanos);
        let should_have_given = now_nanos.saturating_sub(started) / NANOS_PER_PIECE;
        let mut due = should_have_given.saturating_sub(self.pieces_given);
        if due > MOST_PIECES_AT_ONCE {
            self.pieces_given = should_have_given - MOST_PIECES_AT_ONCE;
            due = MOST_PIECES_AT_ONCE;
        }
        self.pieces_given += due;
        due as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 5_000_000_000;

    #[test]
    fn nothing_is_due_at_the_start() {
        let mut clock = PieceClock::default();

        assert_eq!(clock.pieces_due(START), 0);
    }

    #[test]
    fn one_piece_is_due_every_ten_milliseconds() {
        let mut clock = PieceClock::default();
        clock.pieces_due(START);

        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE - 1), 0);
        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE), 1);
        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE), 0);
        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE * 3), 2);
    }

    #[test]
    fn after_a_long_pause_only_a_few_pieces_are_due() {
        let mut clock = PieceClock::default();
        clock.pieces_due(START);

        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE * 500), 5);
        assert_eq!(clock.pieces_due(START + NANOS_PER_PIECE * 501), 1);
    }
}
