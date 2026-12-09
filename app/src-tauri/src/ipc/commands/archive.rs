use std::path::PathBuf;
use std::sync::Arc;

use mailstore_core::maintenance;
use mailstore_core::{LockOwner, PreparedArchive, SharedSession, SystemClock};
use secrecy::ExposeSecret;
use tauri::State;

use super::open::{OpenAttempt, open_and_install};
use super::runtime::{blocking, lock_session, with_archive};
use crate::ipc::IpcError;
use crate::ipc::dto::{
    ArchiveStats, CreatedArchive, CredentialInput, IntegrityReport, ProtectionInput, VaultStatus,
};

#[tauri::command]
#[specta::specta]
pub async fn archive_create(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    root: String,
    protection: ProtectionInput,
) -> Result<CreatedArchive, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    blocking(move || {
        let protection = protection.into_parsed()?;
        let root = PathBuf::from(root);
        lock_session(&session)?.begin_open()?;
        let (prepared, recovery_code) =
            PreparedArchive::create(&root, owner, protection.as_core())?;
        lock_session(&session)?.install(prepared);
        Ok(CreatedArchive {
            recovery_code: recovery_code
                .map(|code| code.to_printable().expose_secret().to_owned()),
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn archive_open(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    root: String,
    credential: CredentialInput,
    confirm_takeover: bool,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    blocking(move || {
        let credential = credential.into_parsed()?;
        let root = PathBuf::from(root);
        let attempt = OpenAttempt {
            root: &root,
            owner,
            credential: &credential,
            confirm_takeover,
        };
        open_and_install(&session, &attempt)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn archive_stats(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<ArchiveStats, IpcError> {
    with_archive(&session, |access| maintenance::stats(access))
        .await
        .map(ArchiveStats::from)
}

#[tauri::command]
#[specta::specta]
pub async fn archive_integrity(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<IntegrityReport, IpcError> {
    with_archive(&session, |access| maintenance::integrity(access))
        .await
        .map(IntegrityReport::from)
}

#[tauri::command]
#[specta::specta]
pub async fn archive_vacuum(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<(), IpcError> {
    with_archive(&session, |access| maintenance::vacuum(access)).await
}
