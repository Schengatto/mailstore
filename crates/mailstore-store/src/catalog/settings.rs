use rusqlite::OptionalExtension;

use super::Catalog;
use super::migrations::catalog_error;
use crate::error::StoreError;

#[cfg(test)]
mod tests;

impl Catalog<'_> {
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.connection()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(catalog_error)
    }

    pub fn put_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
            .map(drop)
            .map_err(catalog_error)
    }
}
