const A_RESTART_IS_THIS_FAR_BACK: u32 = 1000;

pub fn comes_after(counter: u32, newest: Option<u32>) -> bool {
    let Some(newest) = newest else {
        return true;
    };
    if counter > newest {
        return true;
    }
    newest - counter > A_RESTART_IS_THIS_FAR_BACK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_message_and_later_ones_come_after() {
        assert!(comes_after(1, None));
        assert!(comes_after(8, Some(7)));
    }

    #[test]
    fn a_repeated_or_slightly_older_message_does_not() {
        assert!(!comes_after(7, Some(7)));
        assert!(!comes_after(5, Some(7)));
        assert!(!comes_after(1, Some(1001)));
    }

    #[test]
    fn a_counter_that_starts_over_is_an_hmd_that_restarted() {
        assert!(comes_after(1, Some(80_000)));
    }
}
