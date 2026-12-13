use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::error::StoreError;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
#[cfg(windows)]
const ERROR_INVALID_DRIVE: i32 = 15;
#[cfg(windows)]
const ERROR_NOT_READY: i32 = 21;

pub(crate) fn require_archive_root(archive_root: &Path) -> Result<(), StoreError> {
    match fs::metadata(archive_root) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(StoreError::UnexpectedEntry),
        Err(error) if is_missing_media(&error) => Err(StoreError::ArchiveUnavailable),
        Err(error) => Err(error.into()),
    }
}

pub fn canonical_archive_root(archive_root: &Path) -> Result<PathBuf, StoreError> {
    require_archive_root(archive_root)?;
    Ok(fs::canonicalize(archive_root)?)
}

fn is_missing_media(error: &io::Error) -> bool {
    error.kind() == ErrorKind::NotFound || is_missing_drive(error)
}

#[cfg(windows)]
fn is_missing_drive(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(ERROR_NOT_READY | ERROR_INVALID_DRIVE)
    )
}

#[cfg(not(windows))]
fn is_missing_drive(_error: &io::Error) -> bool {
    false
}

pub(crate) fn require_real_directory(path: &Path) -> Result<bool, StoreError> {
    require_entry_kind(path, Metadata::is_dir)
}

pub(crate) fn require_regular_file(path: &Path) -> Result<bool, StoreError> {
    require_entry_kind(path, Metadata::is_file)
}

pub(crate) fn ensure_real_directory(path: &Path) -> Result<bool, StoreError> {
    if require_real_directory(path)? {
        return Ok(false);
    }
    match fs::create_dir(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            require_real_directory(path).map(|_| false)
        }
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn open_regular_file(path: &Path) -> Result<File, StoreError> {
    let file = open_without_following(path).map_err(reject_followed_link)?;
    if is_expected_entry(&file.metadata()?, Metadata::is_file) {
        Ok(file)
    } else {
        Err(StoreError::UnexpectedEntry)
    }
}

fn require_entry_kind(path: &Path, is_kind: fn(&Metadata) -> bool) -> Result<bool, StoreError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_expected_entry(&metadata, is_kind) => Ok(true),
        Ok(_) => Err(StoreError::UnexpectedEntry),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn is_expected_entry(metadata: &Metadata, is_kind: fn(&Metadata) -> bool) -> bool {
    !is_reparse_point(metadata) && is_kind(metadata)
}

#[cfg(windows)]
fn is_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_metadata: &Metadata) -> bool {
    false
}

#[cfg(windows)]
fn open_without_following(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}

#[cfg(unix)]
fn open_without_following(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(not(any(windows, unix)))]
fn open_without_following(path: &Path) -> io::Result<File> {
    File::open(path)
}

fn reject_followed_link(error: io::Error) -> StoreError {
    if is_refused_link(&error) {
        StoreError::UnexpectedEntry
    } else {
        error.into()
    }
}

#[cfg(unix)]
fn is_refused_link(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
}

#[cfg(not(unix))]
fn is_refused_link(_error: &io::Error) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_found_is_missing_media() {
        let error = io::Error::from(ErrorKind::NotFound);
        assert!(is_missing_media(&error));
    }

    #[test]
    fn permission_denied_kind_is_not_missing_media() {
        let error = io::Error::from(ErrorKind::PermissionDenied);
        assert!(!is_missing_media(&error));
    }

    #[cfg(windows)]
    #[test]
    fn device_not_ready_is_missing_media() {
        let error = io::Error::from_raw_os_error(ERROR_NOT_READY);
        assert!(is_missing_media(&error));
    }

    #[cfg(windows)]
    #[test]
    fn invalid_drive_is_missing_media() {
        let error = io::Error::from_raw_os_error(ERROR_INVALID_DRIVE);
        assert!(is_missing_media(&error));
    }

    #[cfg(windows)]
    #[test]
    fn access_denied_os_error_is_not_missing_media() {
        let error = io::Error::from_raw_os_error(5);
        assert!(!is_missing_media(&error));
    }
}
