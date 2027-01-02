use std::path::{Path, PathBuf};

use crate::bounded::read_capped;
use crate::content_hash::ContentHash;
use crate::error::LegacyError;
use crate::media::{open_source_file, real_directory_exists, regular_file_exists};

const BLOBS_DIR: &str = "blobs";
const MAX_BLOB_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn read_blob(archive_dir: &Path, hash: &ContentHash) -> Result<Vec<u8>, LegacyError> {
    let file = open_source_file(&locate_blob(archive_dir, hash)?)?;
    let bytes = read_capped(file, MAX_BLOB_BYTES)?.ok_or(LegacyError::BlobTooLarge)?;
    if hash.matches(&bytes) {
        Ok(bytes)
    } else {
        Err(LegacyError::CorruptBlob)
    }
}

fn locate_blob(archive_dir: &Path, hash: &ContentHash) -> Result<PathBuf, LegacyError> {
    let hex = hash.as_str();
    let blobs = archive_dir.join(BLOBS_DIR);
    let shard = blobs.join(&hex[..2]);
    let file = shard.join(format!("{hex}.eml"));
    let is_present = real_directory_exists(&blobs)?
        && real_directory_exists(&shard)?
        && regular_file_exists(&file)?;
    if is_present {
        Ok(file)
    } else {
        Err(LegacyError::BlobMissing)
    }
}
