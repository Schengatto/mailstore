use std::collections::HashSet;

use mailstore_store::{
    CatalogBatch, FolderId, MessageDigest, MessageMetadata, MessageRef, MessageText, NewMessage,
    NewPlacement, StoreError, Tombstones,
};
use thiserror::Error;

#[derive(Debug, Error)]
enum PendingError {
    #[error("queued placement refers to a message missing from the catalog")]
    MissingMessage,
}

pub(super) struct PendingMessage {
    pub(super) message_ref: MessageRef,
    pub(super) metadata: MessageMetadata,
    pub(super) text: MessageText,
    pub(super) indexed_at: i64,
}

pub(super) struct PendingPlacement {
    pub(super) digest: MessageDigest,
    pub(super) folder: FolderId,
    pub(super) uid: u32,
    pub(super) uid_validity: u32,
    pub(super) flags: Vec<String>,
    pub(super) fetched_at: i64,
}

#[derive(Default)]
pub(super) struct PendingWrites {
    messages: Vec<PendingMessage>,
    placements: Vec<PendingPlacement>,
    queued_digests: HashSet<MessageDigest>,
}

impl PendingWrites {
    pub(super) fn has_message(&self, digest: &MessageDigest) -> bool {
        self.queued_digests.contains(digest)
    }

    pub(super) fn queue_message(&mut self, message: PendingMessage) {
        self.queued_digests.insert(message.message_ref.digest);
        self.messages.push(message);
    }

    pub(super) fn queue_placement(&mut self, placement: PendingPlacement) {
        self.placements.push(placement);
    }

    pub(super) fn clear(&mut self) {
        self.messages.clear();
        self.placements.clear();
        self.queued_digests.clear();
    }

    pub(super) fn write_to(&mut self, batch: &CatalogBatch<'_>) -> Result<(), StoreError> {
        let messages = std::mem::take(&mut self.messages);
        let placements = std::mem::take(&mut self.placements);
        self.queued_digests.clear();
        messages
            .iter()
            .try_for_each(|message| write_message(batch, message))?;
        placements
            .iter()
            .try_for_each(|placement| write_placement(batch, placement))
    }
}

fn write_message(batch: &CatalogBatch<'_>, message: &PendingMessage) -> Result<(), StoreError> {
    if batch.tombstones().contains(&message.message_ref.digest)? {
        return Ok(());
    }
    batch.record_message(&NewMessage {
        message_ref: &message.message_ref,
        metadata: &message.metadata,
        text: &message.text,
        indexed_at: message.indexed_at,
    })?;
    Ok(())
}

fn write_placement(
    batch: &CatalogBatch<'_>,
    placement: &PendingPlacement,
) -> Result<(), StoreError> {
    if batch.tombstones().contains(&placement.digest)? {
        return Ok(());
    }
    let message = batch
        .message_id(&placement.digest)?
        .ok_or_else(|| StoreError::Catalog(Box::new(PendingError::MissingMessage)))?;
    batch.record_placement(&NewPlacement {
        message,
        folder: placement.folder,
        uid: placement.uid,
        uid_validity: placement.uid_validity,
        flags: &placement.flags,
        fetched_at: placement.fetched_at,
    })?;
    Ok(())
}
