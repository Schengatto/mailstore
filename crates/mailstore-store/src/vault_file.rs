use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

use mailstore_vault::VaultHeader;
use tempfile::NamedTempFile;

use crate::durability::{stage_synced, sync_published};
use crate::error::StoreError;
use crate::media_checks::{open_regular_file, require_archive_root};

pub const VAULT_FILE: &str = "vault.json";
pub(crate) const STAGING_PREFIX: &str = ".vault-";
const STAGING_SUFFIX: &str = ".partial";
const MAX_VAULT_BYTES: usize = 64 * 1024;

pub fn read_vault_header(root: &Path) -> Result<VaultHeader, StoreError> {
    require_archive_root(root)?;
    let file = match open_regular_file(&root.join(VAULT_FILE)) {
        Ok(file) => file,
        Err(StoreError::Io(error)) if error.kind() == ErrorKind::NotFound => {
            return Err(StoreError::VaultMissing);
        }
        Err(error) => return Err(error),
    };
    Ok(VaultHeader::from_json(&read_bounded(file)?)?)
}

fn read_bounded(file: File) -> Result<Vec<u8>, StoreError> {
    let mut bytes = Vec::new();
    file.take(MAX_VAULT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_VAULT_BYTES {
        return Err(StoreError::UnexpectedEntry);
    }
    Ok(bytes)
}

pub fn write_new_vault_header(root: &Path, header: &VaultHeader) -> Result<(), StoreError> {
    require_archive_root(root)?;
    let vault_path = root.join(VAULT_FILE);
    match stage_header(root, header)?.persist_noclobber(&vault_path) {
        Ok(_) => {}
        Err(failure) if failure.error.kind() == ErrorKind::AlreadyExists => {
            return Err(StoreError::VaultExists);
        }
        Err(failure) => return Err(failure.error.into()),
    }
    Ok(sync_published(root, &vault_path)?)
}

pub fn replace_vault_header(root: &Path, header: &VaultHeader) -> Result<(), StoreError> {
    require_archive_root(root)?;
    let vault_path = root.join(VAULT_FILE);
    stage_header(root, header)?
        .persist(&vault_path)
        .map_err(|failure| failure.error)?;
    Ok(sync_published(root, &vault_path)?)
}

fn stage_header(root: &Path, header: &VaultHeader) -> Result<NamedTempFile, StoreError> {
    let bytes = header.to_json()?;
    Ok(stage_synced(root, STAGING_PREFIX, STAGING_SUFFIX, &bytes)?)
}

#[cfg(test)]
mod tests;
