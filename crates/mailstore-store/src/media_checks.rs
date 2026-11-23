use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind};
use std::path::Path;

use crate::error::StoreError;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

pub(crate) fn require_archive_root(archive_root: &Path) -> Result<(), StoreError> {
    if require_real_directory(archive_root)? {
        Ok(())
    } else {
        Err(StoreError::ArchiveUnavailable)
    }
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
    let file = open_without_following(path)?;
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
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

#[cfg(not(windows))]
fn open_without_following(path: &Path) -> io::Result<File> {
    File::open(path)
}
