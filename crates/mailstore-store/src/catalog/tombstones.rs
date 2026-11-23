use rusqlite::{Connection, OptionalExtension};

use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::tombstones::Tombstones;

pub struct CatalogTombstones<'catalog> {
    connection: &'catalog Connection,
}

impl<'catalog> CatalogTombstones<'catalog> {
    pub(super) fn new(connection: &'catalog Connection) -> Self {
        Self { connection }
    }
}

fn tombstone_error(error: rusqlite::Error) -> StoreError {
    StoreError::Tombstones(Box::new(error))
}

impl Tombstones for CatalogTombstones<'_> {
    fn contains(&self, digest: &MessageDigest) -> Result<bool, StoreError> {
        let found: Option<i64> = self
            .connection
            .query_row(
                "SELECT 1 FROM tombstones WHERE digest = ?1",
                [digest.as_bytes().as_slice()],
                |row| row.get(0),
            )
            .optional()
            .map_err(tombstone_error)?;
        Ok(found.is_some())
    }

    fn insert(&mut self, digest: MessageDigest) -> Result<(), StoreError> {
        self.connection
            .execute(
                "INSERT OR IGNORE INTO tombstones (digest, deleted_at) VALUES (?1, unixepoch())",
                [digest.as_bytes().as_slice()],
            )
            .map_err(tombstone_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Catalog, CatalogKey};

    #[test]
    fn missing_tombstones_table_surfaces_as_tombstone_error() {
        let root = tempfile::tempdir().expect("temp dir");
        let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).expect("create");
        catalog
            .connection()
            .execute_batch("DROP TABLE tombstones")
            .expect("drop table");
        let digest = MessageDigest::from_bytes([3; 32]);
        let mut tombstones = catalog.tombstones();

        assert!(matches!(
            tombstones.contains(&digest),
            Err(StoreError::Tombstones(_))
        ));
        assert!(matches!(
            tombstones.insert(digest),
            Err(StoreError::Tombstones(_))
        ));
    }
}
