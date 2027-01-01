use std::path::PathBuf;
use std::sync::Arc;

use mailstore_core::maintenance;
use mailstore_core::{
    KnownArchives, LockOwner, PreparedArchive, RootSource, SharedSession, SystemClock,
};
use secrecy::ExposeSecret;
use tauri::State;

use super::open::{OpenAttempt, open_and_install};
use super::runtime::{blocking, lock_session, with_archive};
use crate::ipc::IpcError;
use crate::ipc::dto::{
    ArchiveOpenInput, ArchiveStats, CreatedArchive, IntegrityReport, ProtectionInput,
    RebuildSummaryView, VaultStatus,
};

#[tauri::command]
#[specta::specta]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri injects each managed state as its own parameter"
)]
pub async fn archive_create(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    known_archives: State<'_, Arc<KnownArchives>>,
    root: String,
    protection: ProtectionInput,
) -> Result<CreatedArchive, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    let known_archives = Arc::clone(&known_archives);
    blocking(move || {
        let protection = protection.into_parsed()?;
        let root = PathBuf::from(root);
        lock_session(&session)?.begin_open()?;
        let (prepared, recovery_code) =
            PreparedArchive::create(&root, owner, protection.as_core(), &known_archives)?;
        lock_session(&session)?.install(prepared);
        Ok(CreatedArchive {
            recovery_code: recovery_code.map(|code| code.to_printable().expose_secret().to_owned()),
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn archive_open(
    session: State<'_, SharedSession<SystemClock>>,
    owner: State<'_, LockOwner>,
    known_archives: State<'_, Arc<KnownArchives>>,
    input: ArchiveOpenInput,
) -> Result<VaultStatus, IpcError> {
    let session = Arc::clone(&session);
    let owner = *owner;
    let known_archives = Arc::clone(&known_archives);
    blocking(move || {
        let credential = input.credential.into_parsed()?;
        let root = PathBuf::from(input.root);
        let attempt = OpenAttempt {
            root: RootSource::Picked(&root),
            owner,
            credential: &credential,
            confirm_takeover: input.confirm_takeover,
            known_archives: &known_archives,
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
    with_archive(&session, maintenance::stats)
        .await
        .map(ArchiveStats::from)
}

#[tauri::command]
#[specta::specta]
pub async fn archive_integrity(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<IntegrityReport, IpcError> {
    with_archive(&session, maintenance::integrity)
        .await
        .map(IntegrityReport::from)
}

#[tauri::command]
#[specta::specta]
pub async fn archive_vacuum(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<(), IpcError> {
    with_archive(&session, maintenance::vacuum).await
}

#[tauri::command]
#[specta::specta]
pub async fn archive_rebuild_fts(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<RebuildSummaryView, IpcError> {
    with_archive(&session, maintenance::rebuild_search)
        .await
        .map(RebuildSummaryView::from)
}
