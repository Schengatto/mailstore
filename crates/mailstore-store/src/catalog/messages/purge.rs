use rusqlite::{OptionalExtension, Transaction, params};

use crate::catalog::Catalog;
use crate::catalog::folders::folder_subtree_sql;
use crate::catalog::migrations::catalog_error;
use crate::catalog::tombstones::CatalogTombstones;
use crate::catalog::writes::{FolderId, MessageRowId};
use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::tombstones::Tombstones;

const SUBTREE_IDS_SQL: &str = folder_subtree_sql!();

const SUBTREE_ORPHANS_SQL: &str = concat!(
    "WITH subtree(id) AS (",
    folder_subtree_sql!(),
    ") SELECT m.id, m.digest FROM messages m \
     WHERE EXISTS (SELECT 1 FROM placements p \
                   WHERE p.message_id = m.id AND p.folder_id IN subtree) \
       AND NOT EXISTS (SELECT 1 FROM placements p \
                       WHERE p.message_id = m.id AND p.folder_id NOT IN subtree)"
);

struct Orphan {
    id: i64,
    digest: MessageDigest,
}

impl Catalog<'_> {
    pub fn purge_message(&self, id: MessageRowId) -> Result<Option<MessageDigest>, StoreError> {
        let transaction = self
            .connection()
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let digest: Option<[u8; 32]> = transaction
            .query_row(
                "SELECT digest FROM messages WHERE id = ?1",
                [id.get()],
                |row| row.get(0),
            )
            .optional()
            .map_err(catalog_error)?;
        let Some(bytes) = digest else {
            return Ok(None);
        };
        let digest = MessageDigest::from_bytes(bytes);
        CatalogTombstones::new(&transaction).insert(digest)?;
        delete_message_rows(&transaction, [id.get()])?;
        transaction.commit().map_err(catalog_error)?;
        Ok(Some(digest))
    }

    pub fn purge_folders(
        &self,
        folder: FolderId,
        delete_rows: bool,
    ) -> Result<Vec<MessageDigest>, StoreError> {
        let transaction = self
            .connection()
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let subtree = subtree_folder_ids(&transaction, folder)?;
        let orphans = subtree_orphans(&transaction, folder)?;
        let mut tombstones = CatalogTombstones::new(&transaction);
        for orphan in &orphans {
            tombstones.insert(orphan.digest)?;
        }
        delete_message_rows(&transaction, orphans.iter().map(|orphan| orphan.id))?;
        clear_folders(&transaction, &subtree, delete_rows)?;
        transaction.commit().map_err(catalog_error)?;
        Ok(orphans.into_iter().map(|orphan| orphan.digest).collect())
    }
}

fn subtree_folder_ids(
    transaction: &Transaction<'_>,
    folder: FolderId,
) -> Result<Vec<i64>, StoreError> {
    let mut statement = transaction
        .prepare(SUBTREE_IDS_SQL)
        .map_err(catalog_error)?;
    statement
        .query_map([folder.get()], |row| row.get(0))
        .map_err(catalog_error)?
        .collect::<Result<_, _>>()
        .map_err(catalog_error)
}

fn subtree_orphans(
    transaction: &Transaction<'_>,
    folder: FolderId,
) -> Result<Vec<Orphan>, StoreError> {
    let mut statement = transaction
        .prepare(SUBTREE_ORPHANS_SQL)
        .map_err(catalog_error)?;
    statement
        .query_map([folder.get()], |row| {
            Ok(Orphan {
                id: row.get(0)?,
                digest: MessageDigest::from_bytes(row.get(1)?),
            })
        })
        .map_err(catalog_error)?
        .collect::<Result<_, _>>()
        .map_err(catalog_error)
}

fn delete_message_rows(
    transaction: &Transaction<'_>,
    ids: impl IntoIterator<Item = i64>,
) -> Result<(), StoreError> {
    let mut statement = transaction
        .prepare_cached("DELETE FROM messages WHERE id = ?1")
        .map_err(catalog_error)?;
    for id in ids {
        statement.execute([id]).map_err(catalog_error)?;
    }
    Ok(())
}

fn clear_folders(
    transaction: &Transaction<'_>,
    folders: &[i64],
    delete_rows: bool,
) -> Result<(), StoreError> {
    for folder in folders {
        transaction
            .execute(
                "DELETE FROM placements WHERE folder_id = ?1",
                params![folder],
            )
            .map_err(catalog_error)?;
        if delete_rows {
            transaction
                .execute("DELETE FROM folders WHERE id = ?1", params![folder])
                .map_err(catalog_error)?;
        }
    }
    Ok(())
}
