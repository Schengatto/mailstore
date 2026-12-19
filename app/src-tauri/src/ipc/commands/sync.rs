use std::sync::Arc;

use mailstore_core::{SyncJob, cancel_sync, prepare_sync};
use tauri::State;

use super::runtime::{Session, blocking, lock_session};
use super::sync_run::{SyncRun, launch_sync};
use crate::ipc::IpcError;
use crate::ipc::dto::AccountKey;
use crate::state::AppState;
use crate::sync_events::SyncEventSink;

#[tauri::command]
#[specta::specta]
pub async fn sync_start(
    session: State<'_, Session>,
    state: State<'_, AppState>,
    events: State<'_, SyncEventSink>,
    account_id: AccountKey,
) -> Result<(), IpcError> {
    let shared = Arc::clone(&session);
    let account = account_id.account_id();
    let prepared = {
        let shared = Arc::clone(&shared);
        blocking(move || {
            let mut guard = lock_session(&shared)?;
            Ok(prepare_sync(&mut guard, account)?)
        })
        .await?
    };
    let run = SyncRun {
        job: SyncJob {
            lease: prepared.lease,
            account: prepared.account,
            session: shared,
        },
        remote: Arc::clone(&state.remote),
        providers: Arc::clone(&state.providers),
        account_id,
    };
    launch_sync(run, events.inner().clone());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn sync_cancel(
    session: State<'_, Session>,
    account_id: AccountKey,
) -> Result<(), IpcError> {
    let shared = Arc::clone(&session);
    let account = account_id.account_id();
    blocking(move || {
        let mut guard = lock_session(&shared)?;
        Ok(cancel_sync(&mut guard, account)?)
    })
    .await
}
