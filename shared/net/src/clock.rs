#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockCheck {
    pub their_clock_minus_ours_nanos: i64,
    pub round_trip_nanos: u64,
}

pub fn compare_clocks(
    ping_sent_nanos: u64,
    ping_arrived_nanos: u64,
    pong_sent_nanos: u64,
    pong_arrived_nanos: u64,
) -> ClockCheck {
    let ahead_on_the_way_there = signed_gap(ping_arrived_nanos, ping_sent_nanos);
    let ahead_on_the_way_back = signed_gap(pong_sent_nanos, pong_arrived_nanos);
    let total_nanos = pong_arrived_nanos.saturating_sub(ping_sent_nanos);
    let their_handling_nanos = pong_sent_nanos.saturating_sub(ping_arrived_nanos);
    ClockCheck {
        their_clock_minus_ours_nanos: (ahead_on_the_way_there + ahead_on_the_way_back) / 2,
        round_trip_nanos: total_nanos.saturating_sub(their_handling_nanos),
    }
}

fn signed_gap(later_nanos: u64, earlier_nanos: u64) -> i64 {
    later_nanos.wrapping_sub(earlier_nanos) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_clocks_give_no_difference() {
        let check = compare_clocks(1_000, 1_010, 1_010, 1_020);

        assert_eq!(check.their_clock_minus_ours_nanos, 0);
        assert_eq!(check.round_trip_nanos, 20);
    }

    #[test]
    fn a_clock_that_is_ahead_gives_a_positive_difference() {
        let check = compare_clocks(1_000, 6_010, 6_010, 1_020);

        assert_eq!(check.their_clock_minus_ours_nanos, 5_000);
        assert_eq!(check.round_trip_nanos, 20);
    }

    #[test]
    fn a_clock_that_is_behind_gives_a_negative_difference() {
        let check = compare_clocks(6_000, 1_010, 1_010, 6_020);

        assert_eq!(check.their_clock_minus_ours_nanos, -5_000);
        assert_eq!(check.round_trip_nanos, 20);
    }

    #[test]
    fn time_they_spent_before_answering_is_not_counted_as_travel() {
        let check = compare_clocks(1_000, 1_010, 1_510, 1_520);

        assert_eq!(check.their_clock_minus_ours_nanos, 0);
        assert_eq!(check.round_trip_nanos, 20);
    }
}
