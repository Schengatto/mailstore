use std::marker::PhantomData;
use std::path::Path;

use rusqlite::Connection;

use self::keyed_connection::{Mode, connect};
use crate::error::StoreError;

mod accounts;
mod folders;
mod key;
mod keyed_connection;
mod lookups;
mod maintenance;
mod message_refs;
mod messages;
mod migrations;
mod oauth_tokens;
mod paging;
mod search;
mod settings;
mod tombstones;
mod writes;

pub use accounts::{AccountChanges, AccountRecord};
pub use folders::FolderEntry;
pub use key::CatalogKey;
pub use keyed_connection::CATALOG_SIDE_FILE_SUFFIXES;
pub use maintenance::{CatalogCounts, IntegrityOutcome};
pub use messages::{MessageCursor, MessageDetailRecord, MessageSummaryRecord, SummaryPage};
pub use oauth_tokens::OAuthTokenRecord;
pub use search::{
    CatalogSearch, MAX_PAGE_LIMIT, MessageAnalyzer, MessageText, RebuildFailure, RebuildReport,
    SearchPage, SearchResults, TextExtractor,
};
pub use tombstones::CatalogTombstones;
pub use writes::{
    AccountId, CatalogBatch, FolderId, FolderMark, FolderRecord, MessageMetadata, MessageRowId,
    NewAccount, NewMessage, NewPlacement, PlacementOutcome, RecordedMessage,
};

pub const CATALOG_FILE: &str = "catalog.db";

pub struct Catalog<'vault> {
    connection: Connection,
    vault: PhantomData<&'vault ()>,
}

impl<'vault> Catalog<'vault> {
    pub fn create(archive_root: &Path, key: CatalogKey<'vault>) -> Result<Self, StoreError> {
        Self::connected(archive_root, key, Mode::Create)
    }

    pub fn open(archive_root: &Path, key: CatalogKey<'vault>) -> Result<Self, StoreError> {
        Self::connected(archive_root, key, Mode::Open)
    }

    fn connected(
        archive_root: &Path,
        key: CatalogKey<'vault>,
        mode: Mode,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            connection: connect(archive_root, key, mode)?,
            vault: PhantomData,
        })
    }

    pub fn tombstones(&self) -> CatalogTombstones<'_> {
        CatalogTombstones::new(self.connection())
    }

    pub fn search(&self) -> CatalogSearch<'_> {
        CatalogSearch::new(self.connection())
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }
}

#[cfg(test)]
mod tests {
    use secrecy::SecretBox;

    use super::*;

    fn secret(seed: u8) -> SecretBox<[u8; 32]> {
        SecretBox::new(Box::new([seed; 32]))
    }

    fn pragma_number(catalog: &Catalog<'_>, name: &str) -> i64 {
        catalog
            .connection()
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn pragmas_are_applied() {
        let root = tempfile::tempdir().unwrap();
        let key = secret(3);
        let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
        let journal_mode: String = catalog
            .connection()
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(journal_mode, "delete");
        assert_eq!(pragma_number(&catalog, "synchronous"), 2);
        assert_eq!(pragma_number(&catalog, "foreign_keys"), 1);
        assert_eq!(pragma_number(&catalog, "temp_store"), 2);
    }

    #[test]
    fn sqlite_is_new_enough_for_strict_tables_and_unixepoch() {
        let root = tempfile::tempdir().unwrap();
        let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).unwrap();
        let version: String = catalog
            .connection()
            .query_row("SELECT sqlite_version()", [], |row| row.get(0))
            .unwrap();
        let numbers: Vec<u32> = version
            .split('.')
            .map(|part| part.parse().unwrap())
            .collect();
        assert!((numbers[0], numbers[1]) >= (3, 38), "{version}");
    }

    #[test]
    fn encrypted_file_hides_header_and_content() {
        let root = tempfile::tempdir().unwrap();
        let key = secret(5);
        let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
        catalog
            .connection()
            .execute(
                "INSERT INTO settings (key, value) VALUES ('marker', 'plaintext-marker-7f3a')",
                [],
            )
            .unwrap();
        let cipher_version: String = catalog
            .connection()
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .unwrap();
        assert!(!cipher_version.is_empty());
        drop(catalog);

        let bytes = std::fs::read(root.path().join(CATALOG_FILE)).unwrap();
        let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
        assert!(!contains(b"SQLite format 3"));
        assert!(!contains(b"plaintext-marker-7f3a"));
    }

    #[test]
    fn plaintext_file_keeps_the_sqlite_header() {
        let root = tempfile::tempdir().unwrap();
        drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());
        let bytes = std::fs::read(root.path().join(CATALOG_FILE)).unwrap();
        assert!(bytes.starts_with(b"SQLite format 3"));
    }

    #[test]
    fn no_wal_or_shm_files_after_writes() {
        let root = tempfile::tempdir().unwrap();
        let key = secret(9);
        let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
        catalog
            .connection()
            .execute("INSERT INTO settings (key, value) VALUES ('a', 'b')", [])
            .unwrap();
        let mut names: Vec<String> = std::fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [CATALOG_FILE]);
    }
}
