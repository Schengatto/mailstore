use std::io;

use rusqlite::{Connection, params};

use super::{
    CatalogSearch, MessageText, RebuildFailure, RebuildReport, TextExtractor, upsert_message_text,
};
use crate::blob_store::BlobStore;
use crate::catalog::migrations::catalog_error;
use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::message_ref::MessageRef;

const FALLBACK_ROW_SQL: &str =
    "INSERT OR IGNORE INTO message_text (message_id, subject, from_address)
    SELECT id, coalesce(subject, ''), coalesce(from_address, '') FROM messages WHERE id = ?1";

const REBUILD_INDEX_SQL: &str = "INSERT INTO message_fts (message_fts) VALUES ('rebuild')";

struct StoredMessage {
    id: i64,
    message: MessageRef,
}

impl CatalogSearch<'_> {
    pub fn rebuild(
        &self,
        blobs: &BlobStore<'_>,
        extractor: &impl TextExtractor,
    ) -> Result<RebuildReport, StoreError> {
        let stored_messages = stored_messages(self.connection)?;
        let transaction = self
            .connection
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let mut report = RebuildReport::default();
        for stored in &stored_messages {
            let extracted = extract_text(blobs, extractor, &stored.message);
            record_outcome(self.connection, stored, extracted, &mut report)?;
        }
        self.connection
            .execute(REBUILD_INDEX_SQL, [])
            .map_err(catalog_error)?;
        transaction.commit().map_err(catalog_error)?;
        Ok(report)
    }
}

fn stored_messages(connection: &Connection) -> Result<Vec<StoredMessage>, StoreError> {
    let mut statement = connection
        .prepare("SELECT id, digest, length FROM messages ORDER BY id")
        .map_err(catalog_error)?;
    let rows = statement
        .query_map([], |row| {
            let length: i64 = row.get(2)?;
            Ok(StoredMessage {
                id: row.get(0)?,
                message: MessageRef {
                    digest: MessageDigest::from_bytes(row.get(1)?),
                    length: u64::try_from(length)
                        .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(2, length))?,
                },
            })
        })
        .map_err(catalog_error)?;
    rows.collect::<Result<_, _>>().map_err(catalog_error)
}

fn extract_text(
    blobs: &BlobStore<'_>,
    extractor: &impl TextExtractor,
    message: &MessageRef,
) -> Result<MessageText, StoreError> {
    let mut reader = blobs.open(message)?;
    let text = extractor
        .extract(&mut reader)
        .map_err(StoreError::from_read_error)?;
    io::copy(&mut reader, &mut io::sink()).map_err(StoreError::from_read_error)?;
    Ok(text)
}

fn record_outcome(
    connection: &Connection,
    stored: &StoredMessage,
    extracted: Result<MessageText, StoreError>,
    report: &mut RebuildReport,
) -> Result<(), StoreError> {
    match extracted {
        Ok(text) => {
            let written = upsert_message_text(connection, &stored.message.digest, &text)?;
            report.indexed += usize::from(written);
        }
        Err(error) => {
            report.fallbacks += insert_fallback_row(connection, stored.id)?;
            report.failures.push(RebuildFailure {
                message: stored.message,
                error,
            });
        }
    }
    Ok(())
}

fn insert_fallback_row(connection: &Connection, message_id: i64) -> Result<usize, StoreError> {
    connection
        .execute(FALLBACK_ROW_SQL, params![message_id])
        .map_err(catalog_error)
}
