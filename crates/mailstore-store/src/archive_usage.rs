use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::CATALOG_FILE;
use crate::error::StoreError;
use crate::media_checks::{require_archive_root, require_real_directory, require_regular_file};

#[cfg(test)]
mod tests;

const BLOBS_DIR: &str = "blobs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveUsage {
    pub catalog_bytes: u64,
    pub blob_bytes: u64,
}

pub fn archive_usage(root: &Path) -> Result<ArchiveUsage, StoreError> {
    require_archive_root(root)?;
    Ok(ArchiveUsage {
        catalog_bytes: catalog_bytes(&root.join(CATALOG_FILE))?,
        blob_bytes: blob_bytes(&root.join(BLOBS_DIR))?,
    })
}

fn catalog_bytes(catalog_path: &Path) -> Result<u64, StoreError> {
    if !require_regular_file(catalog_path)? {
        return Ok(0);
    }
    Ok(fs::metadata(catalog_path)?.len())
}

fn blob_bytes(blobs_dir: &Path) -> Result<u64, StoreError> {
    if !require_real_directory(blobs_dir)? {
        return Ok(0);
    }
    let mut pending = vec![blobs_dir.to_path_buf()];
    let mut total = 0;
    while let Some(directory) = pending.pop() {
        total += scan_directory(&directory, &mut pending)?;
    }
    Ok(total)
}

fn scan_directory(directory: &Path, pending: &mut Vec<PathBuf>) -> Result<u64, StoreError> {
    let mut bytes = 0;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            pending.push(entry.path());
        } else if kind.is_file() {
            bytes += entry.metadata()?.len();
        }
    }
    Ok(bytes)
}
