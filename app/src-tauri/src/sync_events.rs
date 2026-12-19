use std::sync::Arc;

use tauri::{AppHandle, Runtime};
use tauri_specta::Event;

use crate::ipc::dto::SyncProgressEvent;

#[derive(Clone)]
pub struct SyncEventSink(Arc<dyn Fn(SyncProgressEvent) + Send + Sync>);

impl SyncEventSink {
    pub fn new(deliver: impl Fn(SyncProgressEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(deliver))
    }

    pub fn emitting<R: Runtime>(handle: AppHandle<R>) -> Self {
        Self::new(move |event| {
            let _ = event.emit(&handle);
        })
    }

    pub fn deliver(&self, event: SyncProgressEvent) {
        (self.0)(event);
    }
}
