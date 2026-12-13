use rusqlite::params;

use super::query::escape_query;
use super::{MAX_PAGE_LIMIT, SearchPage};
use crate::catalog::Catalog;
use crate::catalog::messages::{SummaryPage, summary_from_row};
use crate::catalog::migrations::catalog_error;
use crate::catalog::paging::{page_length, trim_to_page};
use crate::error::StoreError;

const SEARCH_SUMMARIES_SQL: &str = "SELECT m.id, m.subject, m.from_address, m.sent_at, m.length, \
        m.has_attachments
    FROM message_fts
    JOIN messages m ON m.id = message_fts.rowid
    WHERE message_fts MATCH ?1
    ORDER BY bm25(message_fts, 8.0, 3.0, 1.0, 0.5), message_fts.rowid DESC
    LIMIT ?2 OFFSET ?3";

impl Catalog<'_> {
    pub fn search_summaries(
        &self,
        query: &str,
        page: SearchPage,
    ) -> Result<SummaryPage, StoreError> {
        let Some(match_expression) = escape_query(query) else {
            return Ok(SummaryPage::default());
        };
        if page.limit == 0 {
            return Ok(SummaryPage::default());
        }
        let page_size = page.limit.min(MAX_PAGE_LIMIT);
        let mut statement = self
            .connection()
            .prepare_cached(SEARCH_SUMMARIES_SQL)
            .map_err(catalog_error)?;
        let rows: Vec<_> = statement
            .query_map(
                params![
                    match_expression,
                    i64::from(page_size) + 1,
                    i64::from(page.offset)
                ],
                summary_from_row,
            )
            .map_err(catalog_error)?
            .collect::<Result<_, _>>()
            .map_err(catalog_error)?;
        let (messages, has_more) = trim_to_page(rows, page_length(page_size));
        Ok(SummaryPage { messages, has_more })
    }
}
