use rusqlite::{Connection, Row, params};

use self::query::escape_query;
use super::migrations::catalog_error;
use super::paging::{page_length, trim_to_page};
use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::message_ref::MessageRef;

mod query;
mod rebuild;
mod summaries;
#[cfg(test)]
mod tests;
mod types;

pub use types::{
    MessageAnalyzer, MessageText, RebuildFailure, RebuildReport, SearchPage, SearchResults,
    TextExtractor,
};

pub const MAX_PAGE_LIMIT: u32 = 200;

const UPSERT_TEXT_SQL: &str = "INSERT INTO message_text
        (message_id, subject, from_address, body_text, attachments_text)
    SELECT id, coalesce(nullif(?2, ''), subject, ''), coalesce(nullif(?3, ''), from_address, ''),
        ?4, ?5
    FROM messages WHERE digest = ?1
    ON CONFLICT(message_id) DO UPDATE SET
        subject = excluded.subject,
        from_address = excluded.from_address,
        body_text = excluded.body_text,
        attachments_text = excluded.attachments_text";

const DELETE_TEXT_SQL: &str = "DELETE FROM message_text
    WHERE message_id = (SELECT id FROM messages WHERE digest = ?1)";

macro_rules! search_ranking_sql {
    () => {
        "ORDER BY bm25(message_fts, 8.0, 3.0, 1.0, 0.5), message_fts.rowid DESC"
    };
}

pub(crate) use search_ranking_sql;

const SEARCH_SQL: &str = concat!(
    "SELECT messages.digest, messages.length
    FROM message_fts
    JOIN messages ON messages.id = message_fts.rowid
    WHERE message_fts MATCH ?1
    ",
    search_ranking_sql!(),
    "
    LIMIT ?2 OFFSET ?3"
);

pub struct CatalogSearch<'catalog> {
    connection: &'catalog Connection,
}

impl<'catalog> CatalogSearch<'catalog> {
    pub(super) fn new(connection: &'catalog Connection) -> Self {
        Self { connection }
    }

    pub fn index(&self, digest: &MessageDigest, text: &MessageText) -> Result<bool, StoreError> {
        upsert_message_text(self.connection, digest, text)
    }

    pub fn remove(&self, digest: &MessageDigest) -> Result<bool, StoreError> {
        let removed = self
            .connection
            .execute(DELETE_TEXT_SQL, [digest.as_bytes().as_slice()])
            .map_err(catalog_error)?;
        Ok(removed > 0)
    }

    pub fn search(&self, query: &str, page: SearchPage) -> Result<SearchResults, StoreError> {
        let Some(match_expression) = escape_query(query) else {
            return Ok(SearchResults::default());
        };
        if page.limit == 0 {
            return Ok(SearchResults::default());
        }
        let page_size = page.limit.min(MAX_PAGE_LIMIT);
        let fetched = self.matching_messages(&match_expression, page_size + 1, page.offset)?;
        let (messages, has_more) = trim_to_page(fetched, page_length(page_size));
        Ok(SearchResults { messages, has_more })
    }

    fn matching_messages(
        &self,
        match_expression: &str,
        fetch_limit: u32,
        offset: u32,
    ) -> Result<Vec<MessageRef>, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached(SEARCH_SQL)
            .map_err(catalog_error)?;
        let rows = statement
            .query_map(
                params![match_expression, i64::from(fetch_limit), i64::from(offset)],
                |row| message_ref_at(row, 0),
            )
            .map_err(catalog_error)?;
        rows.collect::<Result<_, _>>().map_err(catalog_error)
    }
}

pub(super) fn upsert_message_text(
    connection: &Connection,
    digest: &MessageDigest,
    text: &MessageText,
) -> Result<bool, StoreError> {
    let written = connection
        .execute(
            UPSERT_TEXT_SQL,
            params![
                digest.as_bytes().as_slice(),
                text.subject,
                text.from_address,
                text.body_text,
                text.attachments_text,
            ],
        )
        .map_err(catalog_error)?;
    Ok(written > 0)
}

pub(super) fn message_ref_at(row: &Row<'_>, digest_column: usize) -> rusqlite::Result<MessageRef> {
    let length_column = digest_column + 1;
    let length: i64 = row.get(length_column)?;
    Ok(MessageRef {
        digest: MessageDigest::from_bytes(row.get(digest_column)?),
        length: u64::try_from(length)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(length_column, length))?,
    })
}
