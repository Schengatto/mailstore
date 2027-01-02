use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind};
use std::path::Path;

use crate::error::LegacyError;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

pub(crate) fn real_directory_exists(path: &Path) -> Result<bool, LegacyError> {
    Ok(checked_metadata(path, Metadata::is_dir)?.is_some())
}

pub(crate) fn regular_file_exists(path: &Path) -> Result<bool, LegacyError> {
    Ok(regular_file_metadata(path)?.is_some())
}

pub(crate) fn regular_file_metadata(path: &Path) -> Result<Option<Metadata>, LegacyError> {
    checked_metadata(path, Metadata::is_file)
}

pub(crate) fn open_source_file(path: &Path) -> Result<File, LegacyError> {
    let file = open_without_following(path).map_err(reject_followed_link)?;
    if is_expected_entry(&file.metadata()?, Metadata::is_file) {
        Ok(file)
    } else {
        Err(LegacyError::UnexpectedEntry)
    }
}

fn checked_metadata(
    path: &Path,
    is_kind: fn(&Metadata) -> bool,
) -> Result<Option<Metadata>, LegacyError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_expected_entry(&metadata, is_kind) => Ok(Some(metadata)),
        Ok(_) => Err(LegacyError::UnexpectedEntry),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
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
fn is_reparse_point(metadata: &Metadata) -> bool {
    metadata.is_symlink()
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

fn reject_followed_link(error: io::Error) -> LegacyError {
    if is_refused_link(&error) {
        LegacyError::UnexpectedEntry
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
mod tests;
