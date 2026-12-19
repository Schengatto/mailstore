use std::time::{SystemTime, UNIX_EPOCH};

use mailstore_imap::{Archived, FetchedMessage, MessageOutcome, PlacementOutcome};
use mailstore_store::{
    BlobStore, Catalog, FolderId, MessageAnalyzer, MessageRef, MessageRowId, StoreError, Stored,
    WallClock,
};

use super::pending::{PendingMessage, PendingPlacement, PendingWrites};

#[derive(Clone, Copy)]
pub(super) struct PlacementTarget {
    pub(super) folder: FolderId,
    pub(super) uid_validity: u32,
}

pub(super) struct Archiver<'a, 'vault, A, C> {
    pub(super) catalog: &'a Catalog<'vault>,
    pub(super) blobs: &'a BlobStore<'vault>,
    pub(super) analyzer: &'a A,
    pub(super) clock: &'a C,
}

pub(super) fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    })
}

impl<A: MessageAnalyzer, C: WallClock> Archiver<'_, '_, A, C> {
    pub(super) fn archive(
        &self,
        pending: &mut PendingWrites,
        target: PlacementTarget,
        message: &FetchedMessage,
    ) -> Result<Archived, StoreError> {
        let stored = self
            .blobs
            .put(message.raw.as_slice(), &self.catalog.tombstones())?;
        if matches!(stored, Stored::Tombstoned(_)) {
            return Ok(Archived {
                message: MessageOutcome::Tombstoned,
                placement: PlacementOutcome::Skipped,
            });
        }
        let message_ref = stored.message_ref();
        let (known_row, outcome) = self.queue_message(pending, message_ref, &message.raw)?;
        let placement = self.placement_outcome(known_row, target.folder, message.uid)?;
        pending.queue_placement(PendingPlacement {
            digest: message_ref.digest,
            folder: target.folder,
            uid: message.uid,
            uid_validity: target.uid_validity,
            flags: message.flags.clone(),
            fetched_at: self.now(),
        });
        Ok(Archived {
            message: outcome,
            placement,
        })
    }

    fn queue_message(
        &self,
        pending: &mut PendingWrites,
        message_ref: &MessageRef,
        raw: &[u8],
    ) -> Result<(Option<MessageRowId>, MessageOutcome), StoreError> {
        if pending.has_message(&message_ref.digest) {
            return Ok((None, MessageOutcome::Known));
        }
        if let Some(id) = self.catalog.message_row_id(&message_ref.digest)? {
            return Ok((Some(id), MessageOutcome::Known));
        }
        let (metadata, text) = self.analyzer.analyze(raw);
        pending.queue_message(PendingMessage {
            message_ref: *message_ref,
            metadata,
            text,
            indexed_at: self.now(),
        });
        Ok((None, MessageOutcome::Added))
    }

    fn placement_outcome(
        &self,
        known_row: Option<MessageRowId>,
        folder: FolderId,
        uid: u32,
    ) -> Result<PlacementOutcome, StoreError> {
        let Some(row) = known_row else {
            return Ok(PlacementOutcome::Added);
        };
        let exists = self.catalog.placement_exists(row, folder, uid)?;
        Ok(if exists {
            PlacementOutcome::Updated
        } else {
            PlacementOutcome::Added
        })
    }

    fn now(&self) -> i64 {
        unix_seconds(self.clock.now())
    }
}
