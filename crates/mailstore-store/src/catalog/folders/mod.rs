use rusqlite::{OptionalExtension, Row, params};

use super::Catalog;
use super::migrations::catalog_error;
use super::writes::{AccountId, FolderId};
use crate::error::StoreError;

#[cfg(test)]
mod tests;

macro_rules! folder_subtree_sql {
    () => {
        "SELECT f.id FROM folders f JOIN folders root ON root.id = ?1 \
         WHERE f.id = root.id \
            OR (root.delimiter <> '' AND f.account_id = root.account_id \
                AND substr(f.path, 1, length(root.path) + length(root.delimiter)) \
                    = root.path || root.delimiter)"
    };
}

pub(crate) use folder_subtree_sql;

const FOLDER_COLUMNS: &str = "id, account_id, path, delimiter, display_name";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderEntry {
    pub id: FolderId,
    pub account: AccountId,
    pub path: String,
    pub delimiter: String,
    pub display_name: Option<String>,
}

fn folder_from_row(row: &Row<'_>) -> rusqlite::Result<FolderEntry> {
    Ok(FolderEntry {
        id: FolderId::new(row.get(0)?),
        account: AccountId::new(row.get(1)?),
        path: row.get(2)?,
        delimiter: row.get(3)?,
        display_name: row.get(4)?,
    })
}

impl Catalog<'_> {
    pub fn folders(&self, account: AccountId) -> Result<Vec<FolderEntry>, StoreError> {
        let mut statement = self
            .connection()
            .prepare(&format!(
                "SELECT {FOLDER_COLUMNS} FROM folders WHERE account_id = ?1 ORDER BY path"
            ))
            .map_err(catalog_error)?;
        statement
            .query_map([account.get()], folder_from_row)
            .map_err(catalog_error)?
            .collect::<Result<_, _>>()
            .map_err(catalog_error)
    }

    pub fn folder(&self, id: FolderId) -> Result<Option<FolderEntry>, StoreError> {
        self.connection()
            .query_row(
                &format!("SELECT {FOLDER_COLUMNS} FROM folders WHERE id = ?1"),
                [id.get()],
                folder_from_row,
            )
            .optional()
            .map_err(catalog_error)
    }

    pub fn count_messages(&self, folder: FolderId, recursive: bool) -> Result<u64, StoreError> {
        let sql = if recursive {
            concat!(
                "SELECT count(DISTINCT message_id) FROM placements WHERE folder_id IN (",
                self::folder_subtree_sql!(),
                ")"
            )
        } else {
            "SELECT count(DISTINCT message_id) FROM placements WHERE folder_id = ?1"
        };
        let count: i64 = self
            .connection()
            .query_row(sql, [folder.get()], |row| row.get(0))
            .map_err(catalog_error)?;
        Ok(count.unsigned_abs())
    }

    pub fn set_folder_display_name(
        &self,
        id: FolderId,
        name: Option<&str>,
    ) -> Result<bool, StoreError> {
        let changed = self
            .connection()
            .execute(
                "UPDATE folders SET display_name = ?2 WHERE id = ?1",
                params![id.get(), name],
            )
            .map_err(catalog_error)?;
        Ok(changed > 0)
    }
}
