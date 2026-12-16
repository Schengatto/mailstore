use mailstore_store::{Catalog, FolderId, MessageDigest, MessageRowId};

use crate::error::CoreError;
use crate::folders::find_folder;
use crate::open_archive::ArchiveAccess;
use crate::paging::{Page, PageRequest, page_limit};
use crate::{MessageCursor, MessageDetail, MessageSummary};

pub(crate) fn remove_blobs(
    access: &ArchiveAccess<'_>,
    catalog: &Catalog<'_>,
    digests: &[MessageDigest],
) -> u64 {
    let blobs = access.blobs();
    let mut tombstones = catalog.tombstones();
    for digest in digests {
        let _ = blobs.delete(digest, &mut tombstones);
    }
    digests.len() as u64
}

fn find_message(catalog: &Catalog<'_>, message: MessageRowId) -> Result<MessageDetail, CoreError> {
    catalog.message(message)?.ok_or(CoreError::MessageNotFound)
}

pub fn list(
    access: &ArchiveAccess<'_>,
    folder: FolderId,
    page: PageRequest<MessageCursor>,
) -> Result<Page<MessageSummary, MessageCursor>, CoreError> {
    let limit = page_limit(page.limit)?;
    let catalog = access.catalog()?;
    find_folder(&catalog, folder)?;
    let fetched = catalog.messages_in_folder(folder, page.after, limit)?;
    let next = fetched
        .messages
        .last()
        .filter(|_| fetched.has_more)
        .map(|last| MessageCursor {
            sent_at: last.sent_at,
            id: last.id,
        });
    Ok(Page {
        items: fetched.messages,
        next,
    })
}

pub fn get(access: &ArchiveAccess<'_>, message: MessageRowId) -> Result<MessageDetail, CoreError> {
    find_message(&access.catalog()?, message)
}

pub fn delete(access: &ArchiveAccess<'_>, message: MessageRowId) -> Result<(), CoreError> {
    let catalog = access.catalog()?;
    find_message(&catalog, message)?;
    access.ensure_writable()?;
    let digests: Vec<MessageDigest> = catalog.purge_message(message)?.into_iter().collect();
    remove_blobs(access, &catalog, &digests);
    Ok(())
}

pub fn purge_folder(access: &ArchiveAccess<'_>, folder: FolderId) -> Result<u64, CoreError> {
    let catalog = access.catalog()?;
    let entry = find_folder(&catalog, folder)?;
    access.ensure_account_idle(entry.account)?;
    access.ensure_writable()?;
    let digests = catalog.purge_folders(folder, false)?;
    Ok(remove_blobs(access, &catalog, &digests))
}
