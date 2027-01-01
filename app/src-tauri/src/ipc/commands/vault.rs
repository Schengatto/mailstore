use std::sync::Arc;

use mailstore_core::{
    CoreError, InputField, KnownArchives, LockOwner, RootSource, SharedSession, SystemClock,
    change_password,
};
use mailstore_vault::{VaultError, VaultMode};
use tauri::State;

use super::open::{OpenAttempt, open_and_install, remembered_root};
use super::runtime::{Session, blocking, lock_session};
use crate::ipc::IpcError;
use crate::ipc::dto::{CredentialInput, VaultStatus, calibrated_params, secret};

#[tauri::command]
#[specta::specta]
pub async fn vault_status(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    blocking(move || {
        let guard = lock_session(&session)?;
        Ok(VaultStatus::of(&guard))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_unlock(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    known_archives: State<'_, Arc<KnownArchives>>,
    credential: CredentialInput,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    let known_archives = Arc::clone(&known_archives);
    blocking(move || {
        let credential = credential.into_parsed()?;
        let root = remembered_root(&session)?;
        let attempt = OpenAttempt {
            root: RootSource::Resolved(&root),
            owner,
            credential: &credential,
            confirm_takeover: false,
            known_archives: &known_archives,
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
        require_open_encrypted_archive(&session)?;
        let current = current.into_parsed()?;
        let new_password = secret(InputField::Password, new_password)?;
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

fn require_open_encrypted_archive(session: &Session) -> Result<(), IpcError> {
    let mut guard = lock_session(session)?;
    if guard.archive()?.header().mode() == VaultMode::Plaintext {
        return Err(CoreError::from(VaultError::NotEncrypted).into());
    }
    Ok(())
}
