use std::error::Error;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use super::{
    FolderId, FolderMark, MessageRowId, NewMessage, NewPlacement, PlacementOutcome, RecordedMessage,
};
use crate::catalog::migrations::catalog_error;
use crate::catalog::search::upsert_message_text;
use crate::catalog::tombstones::CatalogTombstones;
use crate::digest::MessageDigest;
use crate::error::StoreError;

const REBIND_CLEANUP_SQL: &str = "DELETE FROM placements
    WHERE folder_id = ?1 AND uid_validity <> ?2
      AND message_id IN (SELECT message_id FROM placements WHERE folder_id = ?1 AND uid_validity = ?2)";

const INSERT_MESSAGE_SQL: &str = "INSERT INTO messages
        (digest, length, message_id, subject, from_address, to_addresses, cc_addresses,
         sent_at, has_attachments, indexed_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) RETURNING id";

const UPDATE_PLACEMENT_SQL: &str = "UPDATE placements
    SET uid_validity = ?4, flags = ?5, fetched_at = ?6
    WHERE message_id = ?1 AND folder_id = ?2 AND uid = ?3";

const INSERT_PLACEMENT_SQL: &str = "INSERT INTO placements
        (message_id, folder_id, uid, uid_validity, flags, fetched_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)";

pub struct CatalogBatch<'catalog> {
    transaction: Transaction<'catalog>,
}

fn value_error(error: impl Error + Send + Sync + 'static) -> StoreError {
    StoreError::Catalog(Box::new(error))
}

impl<'catalog> CatalogBatch<'catalog> {
    pub(super) fn begin(connection: &'catalog Connection) -> Result<Self, StoreError> {
        let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)
            .map_err(catalog_error)?;
        Ok(Self { transaction })
    }

    pub fn tombstones(&self) -> CatalogTombstones<'_> {
        CatalogTombstones::new(&self.transaction)
    }

    pub fn message_id(&self, digest: &MessageDigest) -> Result<Option<MessageRowId>, StoreError> {
        self.transaction
            .query_row(
                "SELECT id FROM messages WHERE digest = ?1",
                [digest.as_bytes().as_slice()],
                |row| row.get(0).map(MessageRowId),
            )
            .optional()
            .map_err(catalog_error)
    }

    pub fn record_message(&self, message: &NewMessage<'_>) -> Result<RecordedMessage, StoreError> {
        if let Some(id) = self.message_id(&message.message_ref.digest)? {
            return Ok(RecordedMessage { id, added: false });
        }
        let id = self.insert_message(message)?;
        upsert_message_text(&self.transaction, &message.message_ref.digest, message.text)?;
        Ok(RecordedMessage { id, added: true })
    }

    fn insert_message(&self, message: &NewMessage<'_>) -> Result<MessageRowId, StoreError> {
        let metadata = message.metadata;
        let length = i64::try_from(message.message_ref.length).map_err(value_error)?;
        let to_addresses = serde_json::to_string(&metadata.to_addresses).map_err(value_error)?;
        let cc_addresses = serde_json::to_string(&metadata.cc_addresses).map_err(value_error)?;
        self.transaction
            .query_row(
                INSERT_MESSAGE_SQL,
                params![
                    message.message_ref.digest.as_bytes().as_slice(),
                    length,
                    metadata.message_id,
                    message.text.subject,
                    message.text.from_address,
                    to_addresses,
                    cc_addresses,
                    metadata.sent_at,
                    metadata.has_attachments,
                    message.indexed_at,
                ],
                |row| row.get(0).map(MessageRowId),
            )
            .map_err(catalog_error)
    }

    pub fn record_placement(
        &self,
        placement: &NewPlacement<'_>,
    ) -> Result<PlacementOutcome, StoreError> {
        let flags = serde_json::to_string(placement.flags).map_err(value_error)?;
        let values = params![
            placement.message.get(),
            placement.folder.get(),
            placement.uid,
            placement.uid_validity,
            flags,
            placement.fetched_at,
        ];
        let updated = self
            .transaction
            .execute(UPDATE_PLACEMENT_SQL, values)
            .map_err(catalog_error)?;
        if updated > 0 {
            return Ok(PlacementOutcome::Updated);
        }
        self.transaction
            .execute(INSERT_PLACEMENT_SQL, values)
            .map_err(catalog_error)?;
        Ok(PlacementOutcome::Added)
    }

    pub fn commit(self, folder: FolderId, mark: FolderMark) -> Result<(), StoreError> {
        self.write_mark(folder, mark)?;
        self.transaction.commit().map_err(catalog_error)
    }

    pub fn complete(self, folder: FolderId, mark: FolderMark) -> Result<(), StoreError> {
        self.write_mark(folder, mark)?;
        self.transaction
            .execute(REBIND_CLEANUP_SQL, params![folder.get(), mark.uid_validity])
            .map_err(catalog_error)?;
        self.transaction.commit().map_err(catalog_error)
    }

    fn write_mark(&self, folder: FolderId, mark: FolderMark) -> Result<(), StoreError> {
        self.transaction
            .execute(
                "UPDATE folders SET uid_validity = ?2, uid_next = ?3 WHERE id = ?1",
                params![folder.get(), mark.uid_validity, mark.uid_next],
            )
            .map(drop)
            .map_err(catalog_error)
    }
}
