use mailstore_store::SearchPage;

use crate::MessageSummary;
use crate::error::CoreError;
use crate::input::InputField;
use crate::open_archive::ArchiveAccess;
use crate::paging::{Page, PageRequest, page_limit};

pub const MAX_SEARCH_OFFSET: u32 = 10_000;
pub const MAX_QUERY_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchCursor {
    pub offset: u32,
}

pub fn query(
    access: &ArchiveAccess<'_>,
    text: &str,
    page: PageRequest<SearchCursor>,
) -> Result<Page<MessageSummary, SearchCursor>, CoreError> {
    let limit = page_limit(page.limit)?;
    let offset = page.after.map_or(0, |cursor| cursor.offset);
    if offset > MAX_SEARCH_OFFSET {
        return Err(CoreError::InvalidInput(InputField::Cursor));
    }
    if text.len() > MAX_QUERY_BYTES {
        return Err(CoreError::InvalidInput(InputField::Query));
    }
    let found = access
        .catalog()?
        .search_summaries(text, SearchPage { offset, limit })?;
    let consumed = offset.saturating_add(found.messages.len() as u32);
    let next = (found.has_more && consumed <= MAX_SEARCH_OFFSET)
        .then_some(SearchCursor { offset: consumed });
    Ok(Page {
        items: found.messages,
        next,
    })
}
