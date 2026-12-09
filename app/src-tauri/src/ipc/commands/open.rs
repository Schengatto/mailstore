use std::path::Path;

use mailstore_core::{
    CoreError, InputField, LockHolder, LockOwner, OpenRequest, PreparedArchive,
};
use mailstore_store::StoreError;

use super::runtime::{Session, lock_session};
use crate::ipc::IpcError;
use crate::ipc::dto::{ParsedCredential, VaultStatus};

pub struct OpenAttempt<'a> {
    pub root: &'a Path,
    pub owner: LockOwner,
    pub credential: &'a ParsedCredential,
    pub confirm_takeover: bool,
}

pub fn open_and_install(
    session: &Session,
    attempt: &OpenAttempt<'_>,
) -> Result<VaultStatus, IpcError> {
    let takeover = begin_open(session, attempt)?;
    let request = OpenRequest {
        root: attempt.root,
        owner: attempt.owner,
        credential: attempt.credential.as_open(),
        takeover: takeover.as_ref(),
    };
    match PreparedArchive::open(request) {
        Ok(prepared) => install(session, prepared),
        Err(error) => Err(remember_holder_and_convert(session, attempt.root, error)),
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
    attempt: &OpenAttempt<'_>,
) -> Result<Option<LockHolder>, IpcError> {
    let mut guard = lock_session(session)?;
    let takeover = if attempt.confirm_takeover {
        let holder = guard
            .takeover_holder(attempt.root)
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
