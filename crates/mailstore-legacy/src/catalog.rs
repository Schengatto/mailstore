mod queries;
mod records;
mod schema;

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::blobs::read_blob;
use crate::content_hash::ContentHash;
use crate::error::LegacyError;
use crate::snapshot::{Snapshot, take_snapshot};

pub use records::{LegacyAccount, LegacyFolder, LegacyMessage, LegacyPlacement, LegacyTombstone};

#[derive(Debug)]
pub struct LegacyArchive {
    connection: Connection,
    schema_version: u32,
    archive_dir: PathBuf,
    _snapshot: Snapshot,
}

impl LegacyArchive {
    pub(crate) fn open(archive_dir: PathBuf) -> Result<Self, LegacyError> {
        let snapshot = take_snapshot(&archive_dir)?;
        let connection = open_copy(&snapshot.catalog_path())?;
        let schema_version = schema::read_schema_version(&connection)?;
        Ok(Self {
            connection,
            schema_version,
            archive_dir,
            _snapshot: snapshot,
        })
    }

    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    pub fn read_message(&self, content_hash: &ContentHash) -> Result<Vec<u8>, LegacyError> {
        read_blob(&self.archive_dir, content_hash)
    }
}

fn open_copy(path: &Path) -> Result<Connection, LegacyError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    connection.pragma_update(None, "query_only", true)?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_an_archive_removes_its_temporary_copy() {
        let archive_dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wal/archives/default");
        let archive = LegacyArchive::open(archive_dir).unwrap();
        let copy = archive._snapshot.catalog_path();
        assert!(copy.is_file());
        drop(archive);
        assert!(!copy.parent().unwrap().exists());
    }
}
