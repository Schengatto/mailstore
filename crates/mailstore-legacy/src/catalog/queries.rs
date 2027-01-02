use rusqlite::Row;
use rusqlite::types::Value;

use crate::content_hash::ContentHash;
use crate::error::LegacyError;

use super::schema::TOMBSTONE_SCHEMA_VERSION;
use super::{
    LegacyAccount, LegacyArchive, LegacyFolder, LegacyMessage, LegacyPlacement, LegacyTombstone,
};

const ACCOUNTS: &str = "SELECT id, provider_id, display_name, kind, host, port, use_ssl, \
    username, last_sync_at FROM accounts ORDER BY id";
const FOLDERS: &str = "SELECT id, account_id, path, delimiter, uidvalidity, uidnext \
    FROM folders ORDER BY id";
const MESSAGES: &str = "SELECT id, content_hash, message_id, subject, from_addr, to_addrs, \
    cc_addrs, date_sent, size_bytes, has_attachments, indexed_at \
    FROM messages ORDER BY id";
const PLACEMENTS: &str = "SELECT id, message_id, folder_id, imap_uid, imap_uidvalidity, flags, \
    fetched_at FROM message_placements ORDER BY id";
const TOMBSTONES: &str = "SELECT content_hash, deleted_at FROM deleted_messages \
    ORDER BY content_hash";
const MAX_REAL_SECONDS: f64 = 1e15;

impl LegacyArchive {
    pub fn accounts(&self) -> Result<Vec<LegacyAccount>, LegacyError> {
        self.records(ACCOUNTS, account)
    }

    pub fn folders(&self) -> Result<Vec<LegacyFolder>, LegacyError> {
        self.records(FOLDERS, folder)
    }

    pub fn messages(&self) -> Result<Vec<LegacyMessage>, LegacyError> {
        self.records(MESSAGES, message)
    }

    pub fn placements(&self) -> Result<Vec<LegacyPlacement>, LegacyError> {
        self.records(PLACEMENTS, placement)
    }

    pub fn tombstones(&self) -> Result<Vec<LegacyTombstone>, LegacyError> {
        if self.schema_version < TOMBSTONE_SCHEMA_VERSION {
            return Ok(Vec::new());
        }
        self.records(TOMBSTONES, tombstone)
    }

    fn records<T>(
        &self,
        sql: &str,
        read: fn(&Row<'_>) -> Result<T, LegacyError>,
    ) -> Result<Vec<T>, LegacyError> {
        let mut statement = self.connection.prepare(sql)?;
        statement.query_and_then([], read)?.collect()
    }
}

fn account(row: &Row<'_>) -> Result<LegacyAccount, LegacyError> {
    Ok(LegacyAccount {
        id: row.get("id")?,
        provider_id: row.get("provider_id")?,
        display_name: row.get("display_name")?,
        kind: row.get("kind")?,
        host: row.get("host")?,
        port: ranged(row, "accounts", "port")?,
        use_ssl: row.get("use_ssl")?,
        username: row.get("username")?,
        last_sync_at: optional_seconds(row, "accounts", "last_sync_at")?,
    })
}

fn folder(row: &Row<'_>) -> Result<LegacyFolder, LegacyError> {
    Ok(LegacyFolder {
        id: row.get("id")?,
        account_id: row.get("account_id")?,
        path: row.get("path")?,
        delimiter: row.get("delimiter")?,
        uidvalidity: ranged(row, "folders", "uidvalidity")?,
        uidnext: ranged(row, "folders", "uidnext")?,
    })
}

fn message(row: &Row<'_>) -> Result<LegacyMessage, LegacyError> {
    Ok(LegacyMessage {
        id: row.get("id")?,
        content_hash: content_hash(row)?,
        message_id: row.get("message_id")?,
        subject: row.get("subject")?,
        from_addr: row.get("from_addr")?,
        to_addrs: string_list(row, "messages", "to_addrs")?,
        cc_addrs: string_list(row, "messages", "cc_addrs")?,
        date_sent: optional_seconds(row, "messages", "date_sent")?,
        size_bytes: ranged(row, "messages", "size_bytes")?,
        has_attachments: row.get("has_attachments")?,
        indexed_at: row.get("indexed_at")?,
    })
}

fn placement(row: &Row<'_>) -> Result<LegacyPlacement, LegacyError> {
    Ok(LegacyPlacement {
        id: row.get("id")?,
        message_id: row.get("message_id")?,
        folder_id: row.get("folder_id")?,
        imap_uid: ranged(row, "message_placements", "imap_uid")?,
        imap_uidvalidity: ranged(row, "message_placements", "imap_uidvalidity")?,
        flags: string_list(row, "message_placements", "flags")?,
        fetched_at: row.get("fetched_at")?,
    })
}

fn tombstone(row: &Row<'_>) -> Result<LegacyTombstone, LegacyError> {
    Ok(LegacyTombstone {
        content_hash: content_hash(row)?,
        deleted_at: row.get("deleted_at")?,
    })
}

fn content_hash(row: &Row<'_>) -> Result<ContentHash, LegacyError> {
    ContentHash::parse(row.get::<_, String>("content_hash")?)
}

fn optional_seconds(
    row: &Row<'_>,
    table: &'static str,
    column: &'static str,
) -> Result<Option<i64>, LegacyError> {
    match row.get::<_, Value>(column)? {
        Value::Null => Ok(None),
        Value::Integer(seconds) => Ok(Some(seconds)),
        Value::Real(seconds) if seconds.abs() <= MAX_REAL_SECONDS => {
            Ok(Some(seconds.floor() as i64))
        }
        _ => Err(LegacyError::ValueOutOfRange { table, column }),
    }
}

fn ranged<T: TryFrom<i64>>(
    row: &Row<'_>,
    table: &'static str,
    column: &'static str,
) -> Result<T, LegacyError> {
    T::try_from(row.get::<_, i64>(column)?)
        .map_err(|_| LegacyError::ValueOutOfRange { table, column })
}

fn string_list(
    row: &Row<'_>,
    table: &'static str,
    column: &'static str,
) -> Result<Vec<String>, LegacyError> {
    serde_json::from_str(&row.get::<_, String>(column)?)
        .map_err(|_| LegacyError::InvalidJsonColumn { table, column })
}
