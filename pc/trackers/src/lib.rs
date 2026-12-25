//! Knows where the body trackers are. So far the only source is a pretend one, for testing without hardware.

mod pretend;

use yume_common::{Pose, TrackerPoses};

pub struct Trackers {
    source: Source,
}

enum Source {
    Nothing,
    Pretend,
}

impl Trackers {
    pub fn none() -> Trackers {
        Trackers {
            source: Source::Nothing,
        }
    }

    pub fn pretend() -> Trackers {
        Trackers {
            source: Source::Pretend,
        }
    }

    pub fn poses(&self, head: Option<Pose>) -> TrackerPoses {
        match (&self.source, head) {
            (Source::Pretend, Some(head)) => pretend::body_under(head),
            _ => TrackerPoses::NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_source_there_are_no_trackers() {
        assert_eq!(
            Trackers::none().poses(Some(Pose::IDENTITY)),
            TrackerPoses::NONE
        );
    }

    #[test]
    fn pretend_trackers_need_a_head_to_hang_under() {
        assert_eq!(Trackers::pretend().poses(None), TrackerPoses::NONE);
        assert_eq!(Trackers::pretend().poses(Some(Pose::IDENTITY)).count(), 3);
    }
}
