use yume_protocol::VideoReport;

const FULL_PERCENT: u32 = 100;
const LOWEST_PERCENT: u32 = 10;
/// After a report with lost frames, this much of the quality is kept.
const KEPT_AFTER_A_LOSS_PERCENT: u32 = 70;
/// After a report without lost frames, this much comes back. The HMD reports five times a second.
const BACK_AFTER_A_GOOD_REPORT_PERCENT: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityReason {
    NothingWasLost,
    FramesWereLost,
    ComingBack,
}

/// How much of the full video rate the Wi-Fi can carry right now. It drops fast and comes back slowly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    pub percent: u32,
    pub reason: QualityReason,
}

impl Quality {
    pub const FULL: Quality = Quality {
        percent: FULL_PERCENT,
        reason: QualityReason::NothingWasLost,
    };

    pub fn after(self, report: VideoReport) -> Quality {
        if report.frames_lost > 0 {
            let kept = self.percent * KEPT_AFTER_A_LOSS_PERCENT / FULL_PERCENT;
            return Quality {
                percent: kept.max(LOWEST_PERCENT),
                reason: QualityReason::FramesWereLost,
            };
        }
        let percent = (self.percent + BACK_AFTER_A_GOOD_REPORT_PERCENT).min(FULL_PERCENT);
        let reason = match percent {
            FULL_PERCENT => QualityReason::NothingWasLost,
            _ => QualityReason::ComingBack,
        };
        Quality { percent, reason }
    }

    pub fn bits_per_second(self, at_full_quality: u32) -> u32 {
        (u64::from(at_full_quality) * u64::from(self.percent) / u64::from(FULL_PERCENT)) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(frames_lost: u16) -> VideoReport {
        VideoReport {
            frames_received: 18,
            frames_lost,
            wants_a_whole_picture: false,
        }
    }

    #[test]
    fn good_wifi_keeps_the_full_quality() {
        assert_eq!(Quality::FULL.after(report(0)), Quality::FULL);
    }

    #[test]
    fn lost_frames_drop_the_quality_at_once() {
        let quality = Quality::FULL.after(report(1));

        assert_eq!(quality.percent, 70);
        assert_eq!(quality.reason, QualityReason::FramesWereLost);
        assert_eq!(quality.bits_per_second(50_000_000), 35_000_000);
    }

    #[test]
    fn it_never_drops_below_a_tenth() {
        let mut quality = Quality::FULL;
        for _ in 0..50 {
            quality = quality.after(report(3));
        }

        assert_eq!(quality.percent, 10);
    }

    #[test]
    fn it_comes_back_much_slower_than_it_dropped() {
        let dropped = Quality::FULL.after(report(1));
        let mut quality = dropped;
        let mut good_reports = 0;
        while quality.percent < 100 {
            quality = quality.after(report(0));
            good_reports += 1;
            assert!(good_reports < 1000);
        }

        assert_eq!(dropped.after(report(0)).reason, QualityReason::ComingBack);
        assert_eq!(good_reports, 15);
        assert_eq!(quality, Quality::FULL);
    }
}
