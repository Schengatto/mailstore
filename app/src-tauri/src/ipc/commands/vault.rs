use std::sync::Arc;

use mailstore_core::{LockOwner, SharedSession, SystemClock, change_password};
use tauri::State;

use super::open::{OpenAttempt, open_and_install, remembered_root};
use super::runtime::{blocking, lock_session};
use crate::ipc::IpcError;
use crate::ipc::dto::{CredentialInput, VaultStatus, calibrated_params, secret};

#[tauri::command]
#[specta::specta]
pub fn vault_status(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<VaultStatus, IpcError> {
    let guard = lock_session(&session)?;
    Ok(VaultStatus::of(&guard))
}

#[tauri::command]
#[specta::specta]
pub async fn vault_unlock(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    credential: CredentialInput,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    blocking(move || {
        let credential = credential.into_parsed()?;
        let root = remembered_root(&session)?;
        let attempt = OpenAttempt {
            root: &root,
            owner,
            credential: &credential,
            confirm_takeover: false,
        };
        open_and_install(&session, &attempt)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_lock(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    blocking(move || {
        let mut guard = lock_session(&session)?;
        guard.lock()?;
        Ok(VaultStatus::of(&guard))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_change_password(
    session: State<'_, SharedSession<SystemClock>>,
    current: CredentialInput,
    new_password: String,
) -> Result<(), IpcError> {
    let session = Arc::clone(&session);
    blocking(move || {
        let current = current.into_parsed()?;
        let new_password = secret(mailstore_core::InputField::Password, new_password)?;
        let params = calibrated_params()?;
        let mut guard = lock_session(&session)?;
        Ok(change_password(
            &mut guard,
            current.as_open(),
            &new_password,
            params,
        )?)
    })
    .await
}
