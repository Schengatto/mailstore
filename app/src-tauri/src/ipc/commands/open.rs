use std::path::Path;

use mailstore_core::{
    CoreError, InputField, KnownArchives, LockHolder, LockOwner, OpenRequest, PreparedArchive,
    RootSource,
};
use mailstore_store::StoreError;

use super::runtime::{Session, lock_session};
use crate::ipc::IpcError;
use crate::ipc::dto::{ParsedCredential, VaultStatus};

pub struct OpenAttempt<'a> {
    pub root: RootSource<'a>,
    pub owner: LockOwner,
    pub credential: &'a ParsedCredential,
    pub confirm_takeover: bool,
    pub known_archives: &'a KnownArchives,
}

pub fn open_and_install(
    session: &Session,
    attempt: &OpenAttempt<'_>,
) -> Result<VaultStatus, IpcError> {
    let root = attempt.root.resolve()?;
    let takeover = begin_open(session, &root, attempt.confirm_takeover)?;
    let request = OpenRequest {
        root: RootSource::Resolved(&root),
        owner: attempt.owner,
        credential: attempt.credential.as_open(),
        takeover: takeover.as_ref(),
        known_archives: attempt.known_archives,
    };
    match PreparedArchive::open(request) {
        Ok(prepared) => install(session, prepared),
        Err(error) => Err(remember_holder_and_convert(session, &root, error)),
    }
}

pub fn remembered_root(session: &Session) -> Result<std::path::PathBuf, IpcError> {
    let guard = lock_session(session)?;
    guard
        .remembered()
        .map(|remembered| remembered.root().to_path_buf())
        .ok_or(IpcError::NoArchiveOpen)
}

fn begin_open(
    session: &Session,
    root: &Path,
    confirm_takeover: bool,
) -> Result<Option<LockHolder>, IpcError> {
    let mut guard = lock_session(session)?;
    let takeover = if confirm_takeover {
        let holder = guard
            .takeover_holder(root)
            .ok_or(CoreError::InvalidInput(InputField::Takeover))?;
        Some(holder)
    } else {
        None
    };
    guard.begin_open()?;
    Ok(takeover)
}

fn install(session: &Session, prepared: PreparedArchive) -> Result<VaultStatus, IpcError> {
    let mut guard = lock_session(session)?;
    guard.install(prepared);
    Ok(VaultStatus::of(&guard))
}

fn remember_holder_and_convert(session: &Session, root: &Path, error: CoreError) -> IpcError {
    if let CoreError::Store(StoreError::ArchiveInUse { holder, .. }) = &error
        && let Ok(mut guard) = lock_session(session)
    {
        guard.note_in_use(root, holder.as_ref().clone());
    }
    error.into()
}
