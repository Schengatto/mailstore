use std::cell::Cell;
use std::time::{Duration, Instant};

use mailstore_imap::{SyncEvent, SyncObserver};

use crate::clock::Clock;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub(crate) struct ThrottledObserver<O, C: Clock> {
    inner: O,
    clock: C,
    last_progress: Cell<Option<Instant>>,
}

impl<O: SyncObserver, C: Clock> ThrottledObserver<O, C> {
    pub(crate) fn new(inner: O, clock: C) -> Self {
        Self {
            inner,
            clock,
            last_progress: Cell::new(None),
        }
    }

    fn admits_progress(&self, done: usize, total: usize) -> bool {
        let now = self.clock.now();
        let spaced = self
            .last_progress
            .get()
            .is_none_or(|last| now.saturating_duration_since(last) >= PROGRESS_INTERVAL);
        let admitted = done == total || spaced;
        if admitted {
            self.last_progress.set(Some(now));
        }
        admitted
    }
}

impl<O: SyncObserver, C: Clock> SyncObserver for ThrottledObserver<O, C> {
    fn on_event(&self, event: SyncEvent) {
        let admitted = match &event {
            SyncEvent::Finished(_) => false,
            SyncEvent::MessageProgress { done, total, .. } => self.admits_progress(*done, *total),
            _ => true,
        };
        if admitted {
            self.inner.on_event(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use mailstore_imap::SyncReport;

    use super::*;
    use crate::sync::test_support::{FakeClock, RecordingObserver};

    const EVENT_SPACING: Duration = Duration::from_millis(10);

    fn progress(done: usize, total: usize) -> SyncEvent {
        SyncEvent::MessageProgress {
            path: "INBOX".to_owned(),
            done,
            total,
        }
    }

    fn throttled() -> (
        ThrottledObserver<RecordingObserver, FakeClock>,
        RecordingObserver,
        FakeClock,
    ) {
        let recorder = RecordingObserver::default();
        let clock = FakeClock::new();
        let observer = ThrottledObserver::new(recorder.clone(), clock.clone());
        (observer, recorder, clock)
    }

    #[test]
    fn progress_at_10ms_spacing_is_thinned() {
        let (observer, recorder, clock) = throttled();

        for done in 1..=50 {
            observer.on_event(progress(done, 1000));
            clock.advance(EVENT_SPACING);
        }

        assert_eq!(recorder.events().len(), 5);
    }

    #[test]
    fn final_progress_always_passes() {
        let (observer, recorder, _clock) = throttled();

        observer.on_event(progress(1, 2));
        observer.on_event(progress(2, 2));

        assert_eq!(recorder.events(), vec![progress(1, 2), progress(2, 2)]);
    }

    #[test]
    fn engine_finished_is_dropped() {
        let (observer, recorder, _clock) = throttled();

        observer.on_event(SyncEvent::Finished(SyncReport::default()));

        assert!(recorder.events().is_empty());
    }

    #[test]
    fn other_events_all_pass() {
        let (observer, recorder, _clock) = throttled();
        let events = vec![
            SyncEvent::Connecting,
            SyncEvent::FoldersListed { total: 3 },
            SyncEvent::BatchCommitted {
                path: "INBOX".to_owned(),
                messages: 10,
            },
            SyncEvent::Connecting,
        ];

        for event in events.clone() {
            observer.on_event(event);
        }

        assert_eq!(recorder.events(), events);
    }
}
