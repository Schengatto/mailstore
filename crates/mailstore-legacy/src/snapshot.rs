use std::fs::OpenOptions;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use crate::error::LegacyError;
use crate::media::{open_source_file, regular_file_metadata};

pub(crate) const CATALOG_FILE: &str = "catalog.db";
const WAL_FILE: &str = "catalog.db-wal";
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_COPY_RETRIES: u32 = 3;
const RETRY_BACKOFF: Duration = Duration::from_millis(50);
const DATABASE_HEADER_LENGTH: u64 = 100;
const WAL_HEADER_LENGTH: u64 = 32;

#[derive(PartialEq, Eq)]
struct FileStamp {
    length: u64,
    modified: SystemTime,
    header: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct Snapshot {
    directory: TempDir,
}

impl Snapshot {
    pub(crate) fn catalog_path(&self) -> PathBuf {
        self.directory.path().join(CATALOG_FILE)
    }
}

pub(crate) fn take_snapshot(archive_dir: &Path) -> Result<Snapshot, LegacyError> {
    copy_until_stable(archive_dir, || copy_catalog(archive_dir, MAX_CATALOG_BYTES))
}

fn copy_until_stable(
    archive_dir: &Path,
    mut copy: impl FnMut() -> Result<Snapshot, LegacyError>,
) -> Result<Snapshot, LegacyError> {
    for attempt in 0..=MAX_COPY_RETRIES {
        thread::sleep(RETRY_BACKOFF * attempt);
        let before = source_stamps(archive_dir)?;
        let copied = copy();
        if source_stamps(archive_dir)? == before {
            return copied;
        }
    }
    Err(LegacyError::SourceChangedDuringCopy)
}

fn source_stamps(archive_dir: &Path) -> Result<[Option<FileStamp>; 2], LegacyError> {
    Ok([
        file_stamp(&archive_dir.join(CATALOG_FILE), DATABASE_HEADER_LENGTH)?,
        file_stamp(&archive_dir.join(WAL_FILE), WAL_HEADER_LENGTH)?,
    ])
}

fn file_stamp(path: &Path, header_length: u64) -> Result<Option<FileStamp>, LegacyError> {
    let Some(metadata) = regular_file_metadata(path)? else {
        return Ok(None);
    };
    let Some(header) = read_header(path, header_length)? else {
        return Ok(None);
    };
    Ok(Some(FileStamp {
        length: metadata.len(),
        modified: metadata.modified()?,
        header,
    }))
}

fn read_header(path: &Path, length: u64) -> Result<Option<Vec<u8>>, LegacyError> {
    let file = match open_source_file(path) {
        Err(LegacyError::Io(error)) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    let mut header = Vec::new();
    file.take(length).read_to_end(&mut header)?;
    Ok(Some(header))
}

fn copy_catalog(archive_dir: &Path, limit: u64) -> Result<Snapshot, LegacyError> {
    let directory = private_temp_dir()?;
    let mut remaining = limit;
    for name in [CATALOG_FILE, WAL_FILE] {
        let source = archive_dir.join(name);
        if name == WAL_FILE && regular_file_metadata(&source)?.is_none() {
            continue;
        }
        remaining -= copy_source_file(&source, &directory.path().join(name), remaining)?;
    }
    Ok(Snapshot { directory })
}

fn copy_source_file(source: &Path, target: &Path, limit: u64) -> Result<u64, LegacyError> {
    let input = open_source_file(source)?;
    if input.metadata()?.len() > limit {
        return Err(LegacyError::CatalogTooLarge);
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let copied = io::copy(&mut input.take(limit.saturating_add(1)), &mut output)?;
    if copied > limit {
        return Err(LegacyError::CatalogTooLarge);
    }
    Ok(copied)
}

fn private_temp_dir() -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("mailstore-legacy-");
    restrict_to_owner(&mut builder);
    builder.tempdir()
}

#[cfg(unix)]
fn restrict_to_owner(builder: &mut tempfile::Builder<'_, '_>) {
    use std::os::unix::fs::PermissionsExt;
    builder.permissions(std::fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_to_owner(_builder: &mut tempfile::Builder<'_, '_>) {}

#[cfg(test)]
mod tests;
