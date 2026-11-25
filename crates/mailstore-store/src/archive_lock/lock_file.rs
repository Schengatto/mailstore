use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::time::SystemTime;

use tempfile::{Builder, NamedTempFile};

use super::record::MAX_LOCK_BYTES;
use crate::durability::{sync_directory, sync_published_entry};
use crate::error::StoreError;
use crate::media_checks::open_regular_file;

const LOCK_FILE: &str = ".lock";
const TEMP_PREFIX: &str = ".lock-";
const TEMP_SUFFIX: &str = ".partial";

pub(crate) fn read(root: &Path) -> Result<Option<(Vec<u8>, SystemTime)>, StoreError> {
    let file = match open_regular_file(&root.join(LOCK_FILE)) {
        Ok(file) => file,
        Err(StoreError::Io(error)) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let modified = file.metadata()?.modified()?;
    Ok(Some((read_bounded(file)?, modified)))
}

fn read_bounded(file: File) -> Result<Vec<u8>, StoreError> {
    let mut bytes = Vec::new();
    file.take(MAX_LOCK_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn publish_new(root: &Path, bytes: &[u8]) -> Result<bool, StoreError> {
    let lock_path = root.join(LOCK_FILE);
    match stage(root, bytes)?.persist_noclobber(&lock_path) {
        Ok(_) => {}
        Err(failure) if failure.error.kind() == ErrorKind::AlreadyExists => return Ok(false),
        Err(failure) => return Err(failure.error.into()),
    }
    sync_published(root, &lock_path)?;
    Ok(true)
}

pub(crate) fn publish_replace(root: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let lock_path = root.join(LOCK_FILE);
    stage(root, bytes)?
        .persist(&lock_path)
        .map_err(|failure| failure.error)?;
    sync_published(root, &lock_path)
}

pub(crate) fn remove(root: &Path) -> Result<(), StoreError> {
    match fs::remove_file(root.join(LOCK_FILE)) {
        Ok(()) => Ok(sync_directory(root)?),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn remove_leftovers(root: &Path) -> Result<(), StoreError> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && is_leftover_name(&entry.file_name()) {
            match fs::remove_file(entry.path()) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
    }
    Ok(())
}

fn is_leftover_name(name: &OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| name.starts_with(TEMP_PREFIX) && name.ends_with(TEMP_SUFFIX))
}

fn stage(root: &Path, bytes: &[u8]) -> Result<NamedTempFile, StoreError> {
    let mut staged = Builder::new()
        .prefix(TEMP_PREFIX)
        .suffix(TEMP_SUFFIX)
        .tempfile_in(root)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    Ok(staged)
}

fn sync_published(root: &Path, lock_path: &Path) -> Result<(), StoreError> {
    sync_published_entry(lock_path)?;
    sync_directory(root)?;
    Ok(())
}
