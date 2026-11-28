use std::sync::{Mutex, PoisonError};

use mailstore_imap::{SyncCancel, SyncEvent, SyncObserver};

#[derive(Default)]
pub struct RecordingObserver {
    events: Mutex<Vec<SyncEvent>>,
    pub cancel_at: Option<(usize, SyncCancel)>,
}

impl RecordingObserver {
    pub fn cancelling_at(done: usize, cancel: SyncCancel) -> Self {
        Self {
            events: Mutex::default(),
            cancel_at: Some((done, cancel)),
        }
    }

    pub fn events(&self) -> Vec<SyncEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl SyncObserver for RecordingObserver {
    fn on_event(&self, event: SyncEvent) {
        if let (SyncEvent::MessageProgress { done, .. }, Some((at, cancel))) =
            (&event, &self.cancel_at)
            && done == at
        {
            cancel.cancel();
        }
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}
