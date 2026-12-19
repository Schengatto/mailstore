use rusqlite::OptionalExtension;

use super::Catalog;
use super::migrations::catalog_error;
use super::writes::MessageRowId;
use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::message_ref::MessageRef;

impl Catalog<'_> {
    pub fn message_ref(&self, id: MessageRowId) -> Result<Option<MessageRef>, StoreError> {
        self.connection()
            .query_row(
                "SELECT digest, length FROM messages WHERE id = ?1",
                [id.get()],
                |row| {
                    let length: i64 = row.get(1)?;
                    Ok(MessageRef {
                        digest: MessageDigest::from_bytes(row.get(0)?),
                        length: u64::try_from(length)
                            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(1, length))?,
                    })
                },
            )
            .optional()
            .map_err(catalog_error)
    }
}
