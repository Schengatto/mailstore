use rusqlite::Row;

use super::writes::{FolderId, MessageRowId};

mod purge;
mod read;
#[cfg(test)]
mod tests;

macro_rules! summary_columns_sql {
    () => {
        "m.id, m.subject, m.from_address, m.sent_at, m.length, m.has_attachments"
    };
}

pub(crate) use summary_columns_sql;

pub(crate) const SUMMARY_COLUMNS: &str = summary_columns_sql!();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageCursor {
    pub sent_at: Option<i64>,
    pub id: MessageRowId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSummaryRecord {
    pub id: MessageRowId,
    pub subject: Option<String>,
    pub from_address: Option<String>,
    pub sent_at: Option<i64>,
    pub length: u64,
    pub has_attachments: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDetailRecord {
    pub summary: MessageSummaryRecord,
    pub message_id: Option<String>,
    pub to_addresses: Vec<String>,
    pub cc_addresses: Vec<String>,
    pub indexed_at: i64,
    pub folders: Vec<FolderId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SummaryPage {
    pub messages: Vec<MessageSummaryRecord>,
    pub has_more: bool,
}

pub(crate) fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<MessageSummaryRecord> {
    let length: i64 = row.get(4)?;
    Ok(MessageSummaryRecord {
        id: MessageRowId::new(row.get(0)?),
        subject: row.get(1)?,
        from_address: row.get(2)?,
        sent_at: row.get(3)?,
        length: u64::try_from(length)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(4, length))?,
        has_attachments: row.get(5)?,
    })
}
