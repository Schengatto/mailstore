use mailstore_store::{AccountId, Catalog, FolderEntry, FolderId};

use crate::accounts::find_record;
use crate::error::CoreError;
use crate::input::{InputField, require_text};
use crate::messages::remove_blobs;
use crate::open_archive::ArchiveAccess;

mod tree;

pub const MAX_FOLDER_NAME_BYTES: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderSummary {
    pub id: FolderId,
    pub account: AccountId,
    pub path: String,
    pub delimiter: String,
    pub display_name: Option<String>,
    pub parent: Option<FolderId>,
}

pub(crate) fn find_folder(
    catalog: &Catalog<'_>,
    folder: FolderId,
) -> Result<FolderEntry, CoreError> {
    catalog.folder(folder)?.ok_or(CoreError::FolderNotFound)
}

fn clean_display_name(display_name: Option<&str>) -> Result<Option<&str>, CoreError> {
    match display_name {
        Some(name) if !name.trim().is_empty() => {
            require_text(InputField::FolderName, name, MAX_FOLDER_NAME_BYTES).map(Some)
        }
        _ => Ok(None),
    }
}

fn list_in(catalog: &Catalog<'_>, account: AccountId) -> Result<Vec<FolderSummary>, CoreError> {
    find_record(catalog, account)?;
    Ok(tree::with_parents(catalog.folders(account)?))
}

pub fn list(
    access: &ArchiveAccess<'_>,
    account: AccountId,
) -> Result<Vec<FolderSummary>, CoreError> {
    list_in(&access.catalog()?, account)
}

pub fn count_messages(
    access: &ArchiveAccess<'_>,
    folder: FolderId,
    recursive: bool,
) -> Result<u64, CoreError> {
    let catalog = access.catalog()?;
    find_folder(&catalog, folder)?;
    Ok(catalog.count_messages(folder, recursive)?)
}

pub fn rename(
    access: &ArchiveAccess<'_>,
    folder: FolderId,
    display_name: Option<&str>,
) -> Result<FolderSummary, CoreError> {
    let catalog = access.catalog()?;
    let entry = find_folder(&catalog, folder)?;
    let display_name = clean_display_name(display_name)?;
    access.ensure_writable()?;
    catalog.set_folder_display_name(folder, display_name)?;
    list_in(&catalog, entry.account)?
        .into_iter()
        .find(|summary| summary.id == folder)
        .ok_or(CoreError::FolderNotFound)
}

pub fn delete(access: &ArchiveAccess<'_>, folder: FolderId) -> Result<u64, CoreError> {
    let catalog = access.catalog()?;
    let entry = find_folder(&catalog, folder)?;
    access.ensure_account_idle(entry.account)?;
    access.ensure_writable()?;
    let digests = catalog.purge_folders(folder, true)?;
    Ok(remove_blobs(access, &catalog, &digests))
}
