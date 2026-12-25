//! Knows where the body trackers are. They are pretend ones, for testing without hardware, or
//! Vive trackers that the program yume-lighthouse reads.

mod lighthouse;
mod pretend;

use lighthouse::Lighthouse;
use std::io;
use std::path::Path;
use yume_common::{Pose, TrackerPoses};

pub struct Trackers {
    source: Source,
}

enum Source {
    Nothing,
    Pretend,
    Lighthouse(Box<Lighthouse>),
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

    /// Starts yume-lighthouse. The roles file says which tracker is worn where. With `pairs`,
    /// a dongle that has no tracker yet takes a tracker that is in its pairing mode.
    pub fn lighthouse(program: &Path, roles_file: &Path, pairs: bool) -> io::Result<Trackers> {
        let lighthouse = Lighthouse::start(program, roles_file, pairs)?;
        Ok(Trackers {
            source: Source::Lighthouse(Box::new(lighthouse)),
        })
    }

    /// Takes in what the trackers reported since the last call.
    pub fn listen(&mut self) {
        if let Source::Lighthouse(lighthouse) = &mut self.source {
            lighthouse.listen();
        }
    }

    pub fn poses(&self, head: Option<Pose>) -> TrackerPoses {
        match (&self.source, head) {
            (Source::Pretend, Some(head)) => pretend::body_under(head),
            (Source::Lighthouse(lighthouse), _) => lighthouse.poses(),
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
