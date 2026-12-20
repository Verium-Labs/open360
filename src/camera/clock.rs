//! A monotonic recording duration, independent of UI refresh and clock changes.
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct RecordingClock {
    accumulated: Duration,
    running_since: Option<Instant>,
}

impl RecordingClock {
    pub(super) fn start(now: Instant) -> Self {
        Self {
            accumulated: Duration::ZERO,
            running_since: Some(now),
        }
    }
    pub(super) fn paused(self) -> bool {
        self.running_since.is_none()
    }
    pub(super) fn elapsed(self, now: Instant) -> Duration {
        self.accumulated
            + self
                .running_since
                .map_or(Duration::ZERO, |start| now.duration_since(start))
    }
    pub(super) fn toggle(&mut self, now: Instant) {
        self.accumulated = self.elapsed(now);
        self.running_since = self.paused().then_some(now);
    }
}

#[test]
fn excludes_pauses_without_rounding_each_segment() {
    let start = Instant::now();
    let mut timer = RecordingClock::start(start);
    let at = |ms| start + Duration::from_millis(ms);
    timer.toggle(at(750));
    assert!(timer.paused());
    assert_eq!(timer.elapsed(at(5000)).as_millis(), 750);
    timer.toggle(at(6000));
    timer.toggle(at(6550));
    assert_eq!(timer.elapsed(at(7000)).as_millis(), 1300);
    timer.toggle(at(8000));
    assert_eq!(timer.elapsed(at(9000)).as_millis(), 2300);
}
