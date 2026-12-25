#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PcTime {
    nanos: u64,
}

impl PcTime {
    pub fn from_nanos(nanos: u64) -> PcTime {
        PcTime { nanos }
    }

    pub fn as_nanos(self) -> u64 {
        self.nanos
    }

    pub fn nanos_since(self, earlier: PcTime) -> u64 {
        self.nanos.saturating_sub(earlier.nanos)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HmdTime {
    nanos: u64,
}

impl HmdTime {
    pub fn from_nanos(nanos: u64) -> HmdTime {
        HmdTime { nanos }
    }

    pub fn as_nanos(self) -> u64 {
        self.nanos
    }

    pub fn nanos_since(self, earlier: HmdTime) -> u64 {
        self.nanos.saturating_sub(earlier.nanos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nanos_go_in_and_come_out_unchanged() {
        assert_eq!(PcTime::from_nanos(42).as_nanos(), 42);
        assert_eq!(HmdTime::from_nanos(42).as_nanos(), 42);
    }

    #[test]
    fn nanos_since_is_the_gap_between_two_times() {
        let earlier = PcTime::from_nanos(1_000);
        let later = PcTime::from_nanos(1_500);

        assert_eq!(later.nanos_since(earlier), 500);
    }

    #[test]
    fn nanos_since_is_zero_when_the_other_time_is_later() {
        let earlier = HmdTime::from_nanos(1_000);
        let later = HmdTime::from_nanos(1_500);

        assert_eq!(earlier.nanos_since(later), 0);
    }

    #[test]
    fn a_later_time_compares_as_greater() {
        assert!(PcTime::from_nanos(2) > PcTime::from_nanos(1));
    }
}
