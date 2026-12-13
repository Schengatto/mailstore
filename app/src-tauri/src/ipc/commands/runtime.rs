use std::sync::{Arc, MutexGuard};

use mailstore_core::{ArchiveAccess, CoreError, SharedSession, SystemClock, VaultSession};

use crate::ipc::IpcError;

pub type Session = SharedSession<SystemClock>;

pub fn lock_session(
    session: &Session,
) -> Result<MutexGuard<'_, VaultSession<SystemClock>>, IpcError> {
    session.lock().map_err(|_| IpcError::SessionUnavailable)
}

pub async fn blocking<T, F>(work: F) -> Result<T, IpcError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, IpcError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| IpcError::SessionUnavailable)?
}

pub async fn with_archive<T, F>(session: &Session, work: F) -> Result<T, IpcError>
where
    T: Send + 'static,
    F: FnOnce(&ArchiveAccess<'_>) -> Result<T, CoreError> + Send + 'static,
{
    let session = Arc::clone(session);
    blocking(move || {
        let mut guard = lock_session(&session)?;
        let access = guard.archive()?;
        Ok(work(&access)?)
    })
    .await
}
