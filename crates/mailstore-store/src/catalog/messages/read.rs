use rusqlite::{OptionalExtension, Row, params};

use super::{
    MessageCursor, MessageDetailRecord, SUMMARY_COLUMNS, SummaryPage, summary_columns_sql,
    summary_from_row,
};
use crate::catalog::Catalog;
use crate::catalog::migrations::catalog_error;
use crate::catalog::paging::{page_length, trim_to_page};
use crate::catalog::search::MAX_PAGE_LIMIT;
use crate::catalog::writes::{FolderId, MessageRowId};
use crate::error::StoreError;

const FOLDER_PAGE_SQL: &str = concat!(
    "SELECT ",
    summary_columns_sql!(),
    "
    FROM messages m
    WHERE m.id IN (SELECT message_id FROM placements WHERE folder_id = ?1)
      AND (?3 IS NULL
        OR (?2 IS NULL AND m.sent_at IS NULL AND m.id < ?3)
        OR (?2 IS NOT NULL AND (m.sent_at < ?2 OR (m.sent_at = ?2 AND m.id < ?3)
                                OR m.sent_at IS NULL)))
    ORDER BY m.sent_at IS NULL, m.sent_at DESC, m.id DESC LIMIT ?4"
);

const DETAIL_EXTRA_COLUMNS: &str = "m.message_id, m.to_addresses, m.cc_addresses, m.indexed_at";

const FOLDERS_OF_MESSAGE_SQL: &str =
    "SELECT DISTINCT folder_id FROM placements WHERE message_id = ?1 ORDER BY folder_id";

fn decode_addresses(row: &Row<'_>, column: usize) -> rusqlite::Result<Vec<String>> {
    let encoded: String = row.get(column)?;
    serde_json::from_str(&encoded).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, error.into())
    })
}

impl Catalog<'_> {
    pub fn messages_in_folder(
        &self,
        folder: FolderId,
        after: Option<MessageCursor>,
        limit: u32,
    ) -> Result<SummaryPage, StoreError> {
        let page_size = limit.clamp(1, MAX_PAGE_LIMIT);
        let cursor_sent_at = after.and_then(|cursor| cursor.sent_at);
        let cursor_id = after.map(|cursor| cursor.id.get());
        let mut statement = self
            .connection()
            .prepare_cached(FOLDER_PAGE_SQL)
            .map_err(catalog_error)?;
        let rows: Vec<_> = statement
            .query_map(
                params![
                    folder.get(),
                    cursor_sent_at,
                    cursor_id,
                    i64::from(page_size) + 1
                ],
                summary_from_row,
            )
            .map_err(catalog_error)?
            .collect::<Result<_, _>>()
            .map_err(catalog_error)?;
        let (messages, has_more) = trim_to_page(rows, page_length(page_size));
        Ok(SummaryPage { messages, has_more })
    }

    pub fn message(&self, id: MessageRowId) -> Result<Option<MessageDetailRecord>, StoreError> {
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS}, {DETAIL_EXTRA_COLUMNS} FROM messages m WHERE m.id = ?1"
        );
        let found = self
            .connection()
            .query_row(&sql, [id.get()], |row| {
                Ok(MessageDetailRecord {
                    summary: summary_from_row(row)?,
                    message_id: row.get(6)?,
                    to_addresses: decode_addresses(row, 7)?,
                    cc_addresses: decode_addresses(row, 8)?,
                    indexed_at: row.get(9)?,
                    folders: Vec::new(),
                })
            })
            .optional()
            .map_err(catalog_error)?;
        let Some(mut detail) = found else {
            return Ok(None);
        };
        detail.folders = self.folders_of_message(id)?;
        Ok(Some(detail))
    }

    fn folders_of_message(&self, id: MessageRowId) -> Result<Vec<FolderId>, StoreError> {
        let mut statement = self
            .connection()
            .prepare_cached(FOLDERS_OF_MESSAGE_SQL)
            .map_err(catalog_error)?;
        statement
            .query_map([id.get()], |row| row.get(0).map(FolderId::new))
            .map_err(catalog_error)?
            .collect::<Result<_, _>>()
            .map_err(catalog_error)
    }
}
