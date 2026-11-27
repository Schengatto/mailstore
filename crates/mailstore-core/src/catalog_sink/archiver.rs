use std::time::{SystemTime, UNIX_EPOCH};

use mailstore_imap::{Archived, FetchedMessage, MessageOutcome, PlacementOutcome};
use mailstore_store::{
    BlobStore, CatalogBatch, FolderId, MessageAnalyzer, MessageRef, MessageRowId, NewMessage,
    NewPlacement, PlacementOutcome as StorePlacementOutcome, StoreError, Stored, WallClock,
};

#[derive(Clone, Copy)]
pub(super) struct PlacementTarget {
    pub(super) folder: FolderId,
    pub(super) uid_validity: u32,
}

pub(super) struct Archiver<'a, 'vault, A, C> {
    pub(super) blobs: &'a BlobStore<'vault>,
    pub(super) analyzer: &'a A,
    pub(super) clock: &'a C,
}

pub(super) fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    })
}

fn placement_outcome(outcome: StorePlacementOutcome) -> PlacementOutcome {
    match outcome {
        StorePlacementOutcome::Added => PlacementOutcome::Added,
        StorePlacementOutcome::Updated => PlacementOutcome::Updated,
    }
}

impl<A: MessageAnalyzer, C: WallClock> Archiver<'_, '_, A, C> {
    pub(super) fn archive(
        &self,
        batch: &CatalogBatch<'_>,
        target: PlacementTarget,
        message: &FetchedMessage,
    ) -> Result<Archived, StoreError> {
        let stored = self
            .blobs
            .put(message.raw.as_slice(), &batch.tombstones())?;
        if matches!(stored, Stored::Tombstoned(_)) {
            return Ok(Archived {
                message: MessageOutcome::Tombstoned,
                placement: PlacementOutcome::Skipped,
            });
        }
        let (row, outcome) = self.message_row(batch, stored.message_ref(), &message.raw)?;
        let placement = batch.record_placement(&NewPlacement {
            message: row,
            folder: target.folder,
            uid: message.uid,
            uid_validity: target.uid_validity,
            flags: &message.flags,
            fetched_at: self.now(),
        })?;
        Ok(Archived {
            message: outcome,
            placement: placement_outcome(placement),
        })
    }

    fn message_row(
        &self,
        batch: &CatalogBatch<'_>,
        message_ref: &MessageRef,
        raw: &[u8],
    ) -> Result<(MessageRowId, MessageOutcome), StoreError> {
        if let Some(id) = batch.message_id(&message_ref.digest)? {
            return Ok((id, MessageOutcome::Known));
        }
        let (metadata, text) = self.analyzer.analyze(raw);
        let recorded = batch.record_message(&NewMessage {
            message_ref,
            metadata: &metadata,
            text: &text,
            indexed_at: self.now(),
        })?;
        let outcome = if recorded.added {
            MessageOutcome::Added
        } else {
            MessageOutcome::Known
        };
        Ok((recorded.id, outcome))
    }

    fn now(&self) -> i64 {
        unix_seconds(self.clock.now())
    }
}
