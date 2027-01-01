use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use crate::durability::{stage_synced, sync_published};

const STAGING_PREFIX: &str = ".staged-";
const STAGING_SUFFIX: &str = ".partial";

pub fn write_file_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "path has no parent directory"))?;
    stage_synced(directory, STAGING_PREFIX, STAGING_SUFFIX, bytes)?
        .persist(path)
        .map_err(|failure| failure.error)?;
    sync_published(directory, path)
}

pub fn read_file_bounded(path: &Path, max_bytes: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(ErrorKind::InvalidData, "file is too large"));
    }
    Ok(Some(bytes))
}
