use std::sync::{Arc, PoisonError};

use mailstore_core::{
    CoreError, ImapFailure, LeaseId, RemoteServices, SyncContext, SyncJob, SyncSummary,
    SystemClock, run_sync,
};
use mailstore_imap::{SyncEvent, SyncObserver};
use mailstore_providers::ProviderCatalog;

use super::runtime::Session;
use crate::ipc::dto::{AccountKey, SyncProgressEvent, finished_of, progress_of};
use crate::sync_events::SyncEventSink;

pub struct SyncRun {
    pub job: SyncJob<SystemClock>,
    pub remote: Arc<RemoteServices>,
    pub providers: Arc<ProviderCatalog>,
    pub account_id: AccountKey,
}

struct ProgressForwarder {
    account_id: AccountKey,
    events: SyncEventSink,
}

impl SyncObserver for ProgressForwarder {
    fn on_event(&self, event: SyncEvent) {
        let Some(progress) = progress_of(event) else {
            return;
        };
        self.events.deliver(SyncProgressEvent {
            account_id: self.account_id.clone(),
            progress,
        });
    }
}

pub fn launch_sync(run: SyncRun, events: SyncEventSink) {
    let SyncRun {
        job,
        remote,
        providers,
        account_id,
    } = run;
    let lease_id = job.lease.id();
    let session = Arc::clone(&job.session);
    let forwarder = ProgressForwarder {
        account_id: account_id.clone(),
        events: events.clone(),
    };
    let running = tauri::async_runtime::spawn_blocking(move || {
        let context = SyncContext {
            remote: &remote,
            providers: &providers,
        };
        tauri::async_runtime::block_on(run_sync(job, context, &forwarder))
    });
    tauri::async_runtime::spawn(async move {
        let summary = summary_after_run(running.await, &session, lease_id);
        events.deliver(SyncProgressEvent {
            account_id,
            progress: finished_of(summary),
        });
    });
}

pub fn summary_after_run<RunError>(
    joined: Result<SyncSummary, RunError>,
    session: &Session,
    lease_id: LeaseId,
) -> SyncSummary {
    joined.unwrap_or_else(|_| {
        session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .end_sync(lease_id);
        SyncSummary::from_error(CoreError::Imap(ImapFailure::Internal))
    })
}
