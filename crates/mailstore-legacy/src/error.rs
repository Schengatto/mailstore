use std::io;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LegacyError {
    #[error("legacy data I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("legacy catalog operation failed: {0}")]
    Catalog(#[from] rusqlite::Error),
    #[error("legacy data folder is not available")]
    DataDirUnavailable,
    #[error("invalid legacy archive name")]
    InvalidArchiveName,
    #[error("legacy archive does not exist")]
    ArchiveNotFound,
    #[error("unexpected link or special file in the legacy data folder")]
    UnexpectedEntry,
    #[error("legacy catalog kept changing while it was copied")]
    SourceChangedDuringCopy,
    #[error("legacy catalog is too large to copy")]
    CatalogTooLarge,
    #[error("legacy catalog schema version is missing or unreadable")]
    InvalidSchemaVersion,
    #[error("legacy catalog schema version {0} is not supported")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid JSON list in {table}.{column}")]
    InvalidJsonColumn {
        table: &'static str,
        column: &'static str,
    },
    #[error("value out of range in {table}.{column}")]
    ValueOutOfRange {
        table: &'static str,
        column: &'static str,
    },
    #[error("content hash is not 64 lowercase hexadecimal characters")]
    InvalidContentHash,
    #[error("message blob is missing")]
    BlobMissing,
    #[error("message blob is too large")]
    BlobTooLarge,
    #[error("message blob does not match its content hash")]
    CorruptBlob,
    #[error("credentials file is too large")]
    CredentialsTooLarge,
    #[error("encrypted credentials file has an unknown format")]
    CredentialsBadMagic,
    #[error("encrypted credentials file is truncated")]
    CredentialsTruncated,
    #[error("key derivation parameters are out of bounds")]
    ScryptParametersOutOfBounds,
    #[error("wrong password or corrupt credentials file")]
    WrongPasswordOrCorrupt,
    #[error("credentials are encrypted and no password was given")]
    PasswordRequired,
    #[error("credentials file version is not supported")]
    UnsupportedCredentialsVersion,
    #[error("credentials file is malformed")]
    CredentialsMalformed,
}
