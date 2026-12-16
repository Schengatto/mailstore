#[cfg(unix)]
use std::fs::OpenOptions;
#[cfg(unix)]
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension};

use super::CATALOG_FILE;
use super::key::CatalogKey;
use super::migrations::{MIGRATIONS, catalog_error, migrate, schema_version, supported_version};
use crate::error::StoreError;
use crate::media_checks::{require_archive_root, require_regular_file};

pub const CATALOG_SIDE_FILE_SUFFIXES: [&str; 3] = ["-journal", "-wal", "-shm"];
#[cfg(unix)]
const PRIVATE_FILE_MODE: u32 = 0o600;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Open,
    Create,
}

impl Mode {
    fn flags(self) -> OpenFlags {
        let base = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        match self {
            Self::Open => base,
            Self::Create => base | OpenFlags::SQLITE_OPEN_CREATE,
        }
    }
}

pub(super) fn connect(
    archive_root: &Path,
    key: CatalogKey<'_>,
    mode: Mode,
) -> Result<Connection, StoreError> {
    require_archive_root(archive_root)?;
    let path = resolve_root(archive_root)?.join(CATALOG_FILE);
    let exists = require_regular_file(&path)?;
    if !exists && mode == Mode::Open {
        return Err(StoreError::CatalogMissing);
    }
    for suffix in CATALOG_SIDE_FILE_SUFFIXES {
        require_regular_file(&side_file_path(&path, suffix))?;
    }
    if !exists {
        create_private_file(&path)?;
    }
    let mut connection = Connection::open_with_flags(&path, mode.flags()).map_err(catalog_error)?;
    apply_key(&connection, key)?;
    require_state_for(&connection, mode)?;
    apply_pragmas(&connection)?;
    migrate(&mut connection, MIGRATIONS)?;
    Ok(connection)
}

fn apply_key(connection: &Connection, key: CatalogKey<'_>) -> Result<(), StoreError> {
    let Some(statement) = key.key_statement() else {
        return Ok(());
    };
    connection
        .execute_batch("PRAGMA cipher_memory_security = ON")
        .map_err(catalog_error)?;
    connection
        .execute_batch(statement.as_str())
        .map_err(keying_failed)?;
    drop(statement);
    let cipher_version: Option<String> = connection
        .query_row("PRAGMA cipher_version", [], |row| row.get(0))
        .optional()
        .map_err(catalog_error)?;
    match cipher_version {
        Some(version) if !version.is_empty() => Ok(()),
        _ => Err(StoreError::CatalogUnencrypted),
    }
}

fn keying_failed(_error: rusqlite::Error) -> StoreError {
    StoreError::Catalog("catalog keying failed".into())
}

#[cfg(unix)]
fn resolve_root(archive_root: &Path) -> Result<PathBuf, StoreError> {
    Ok(std::fs::canonicalize(archive_root)?)
}

#[cfg(not(unix))]
fn resolve_root(archive_root: &Path) -> Result<PathBuf, StoreError> {
    Ok(archive_root.to_path_buf())
}

fn side_file_path(catalog_path: &Path, suffix: &str) -> PathBuf {
    let mut side_file = catalog_path.as_os_str().to_owned();
    side_file.push(suffix);
    PathBuf::from(side_file)
}

#[cfg(unix)]
fn create_private_file(path: &Path) -> Result<(), StoreError> {
    use std::os::unix::fs::OpenOptionsExt;

    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE_MODE)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(unix))]
fn create_private_file(_path: &Path) -> Result<(), StoreError> {
    Ok(())
}

fn require_state_for(connection: &Connection, mode: Mode) -> Result<(), StoreError> {
    let schema_entries: i64 = connection
        .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
        .map_err(rejected_key_or_catalog_error)?;
    let found = schema_version(connection)?;
    let supported = supported_version();
    match mode {
        Mode::Open if found == 0 => Err(StoreError::CatalogMissing),
        Mode::Create if found > 0 || schema_entries > 0 => Err(StoreError::CatalogExists),
        _ if found > supported => Err(StoreError::CatalogTooNew { found, supported }),
        _ => Ok(()),
    }
}

fn rejected_key_or_catalog_error(error: rusqlite::Error) -> StoreError {
    match error {
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::NotADatabase => {
            StoreError::CatalogKeyRejected
        }
        other => catalog_error(other),
    }
}

fn apply_pragmas(connection: &Connection) -> Result<(), StoreError> {
    let journal_mode: String = connection
        .query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))
        .map_err(catalog_error)?;
    if !journal_mode.eq_ignore_ascii_case("delete") {
        return Err(StoreError::Catalog(
            format!("catalog journal mode is {journal_mode}, expected delete").into(),
        ));
    }
    connection
        .execute_batch(
            "PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY; \
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(catalog_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::SecretBox;

    #[test]
    fn keying_turns_memory_security_on() {
        let secret = SecretBox::new(Box::new([7u8; 32]));
        let connection = Connection::open_in_memory().unwrap();

        apply_key(&connection, CatalogKey::Encrypted(&secret)).unwrap();

        let state: String = connection
            .query_row("PRAGMA cipher_memory_security", [], |row| row.get(0))
            .unwrap();
        assert_eq!(state, "1");
    }

    #[test]
    fn side_file_path_appends_the_suffix_to_the_catalog_name() {
        let side_file = side_file_path(Path::new("archive/catalog.db"), "-journal");
        assert_eq!(side_file, Path::new("archive/catalog.db-journal"));
    }

    #[test]
    fn keying_failure_does_not_carry_the_statement_text() {
        let statement = "PRAGMA key = \"x'c0ffee00c0ffee00'\"";
        let leaking_error = rusqlite::Error::SqlInputError {
            error: rusqlite::ffi::Error::new(1),
            msg: "syntax error".to_owned(),
            sql: statement.to_owned(),
            offset: 0,
        };

        let mapped = keying_failed(leaking_error);

        assert!(matches!(mapped, StoreError::Catalog(_)));
        for rendered in [format!("{mapped}"), format!("{mapped:?}")] {
            assert!(!rendered.contains("c0ffee"), "{rendered}");
            assert!(!rendered.contains("PRAGMA"), "{rendered}");
        }
    }
}
