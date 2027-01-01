use rusqlite::Connection;
use rusqlite::types::Value;

use crate::error::LegacyError;

const NEWEST_SCHEMA_VERSION: u32 = 3;
pub(super) const TOMBSTONE_SCHEMA_VERSION: u32 = 3;

const HAS_VERSION_TABLE: &str =
    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_version')";

pub(super) fn read_schema_version(connection: &Connection) -> Result<u32, LegacyError> {
    let has_table: bool = connection.query_row(HAS_VERSION_TABLE, [], |row| row.get(0))?;
    if !has_table {
        return Err(LegacyError::InvalidSchemaVersion);
    }
    let stored: Value = connection
        .query_row("SELECT MAX(version) FROM schema_version", [], |row| {
            row.get(0)
        })
        .map_err(|_| LegacyError::InvalidSchemaVersion)?;
    supported_version(stored)
}

fn supported_version(stored: Value) -> Result<u32, LegacyError> {
    let Value::Integer(number) = stored else {
        return Err(LegacyError::InvalidSchemaVersion);
    };
    match u32::try_from(number) {
        Ok(version @ 1..=NEWEST_SCHEMA_VERSION) => Ok(version),
        Ok(version) if version > NEWEST_SCHEMA_VERSION => {
            Err(LegacyError::UnsupportedSchemaVersion(version))
        }
        _ => Err(LegacyError::InvalidSchemaVersion),
    }
}
