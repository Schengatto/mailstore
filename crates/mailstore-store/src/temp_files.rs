use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use crate::error::StoreError;

pub(crate) const TEMP_PREFIX: &str = "tmp-";
pub(crate) const TEMP_SUFFIX: &str = ".partial";

pub(crate) fn sweep(blobs_dir: &Path) -> Result<usize, StoreError> {
    let entries = match fs::read_dir(blobs_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        if is_temp_file_name(&entry.file_name()) && remove_if_present(&entry.path())? {
            removed += 1;
        }
    }
    Ok(removed)
}

fn is_temp_file_name(name: &OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| name.starts_with(TEMP_PREFIX) && name.ends_with(TEMP_SUFFIX))
}

fn remove_if_present(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
