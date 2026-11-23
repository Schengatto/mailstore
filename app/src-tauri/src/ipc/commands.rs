use mailstore_core::{SharedSession, SystemClock};
use serde::Serialize;
use specta::Type;
use tauri::State;

use super::error::IpcError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub locked: bool,
}

#[tauri::command]
#[specta::specta]
pub fn vault_status(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<VaultStatus, IpcError> {
    let guard = session.lock().map_err(|_| IpcError::SessionUnavailable)?;
    Ok(VaultStatus {
        locked: guard.is_locked(),
    })
}
