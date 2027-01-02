#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("malformed vault header: {0}")]
    MalformedHeader(String),
    #[error("unsupported vault version {0}")]
    UnsupportedVersion(u32),
    #[error("key derivation parameters are out of bounds")]
    KdfParamsOutOfBounds,
    #[error("wrong credential or tampered vault header")]
    InvalidCredentials,
    #[error("archive is not encrypted")]
    NotEncrypted,
    #[error("malformed recovery code")]
    MalformedRecoveryCode,
    #[error("password must not be empty")]
    EmptyPassword,
    #[error("system random source is unavailable")]
    RandomUnavailable,
    #[error("key derivation failed")]
    KeyDerivation,
    #[error("authenticated encryption failed")]
    EncryptionFailed,
    #[error("vault header could not be serialized: {0}")]
    HeaderSerialization(String),
    #[error("blob is corrupted or belongs to another archive")]
    BlobCorrupted,
    #[error("blob is truncated")]
    BlobTruncated,
    #[error("unsupported blob version {0}")]
    UnsupportedBlobVersion(u8),
    #[error("blob is too large")]
    BlobTooLarge,
}

impl From<VaultError> for std::io::Error {
    fn from(error: VaultError) -> Self {
        std::io::Error::new(std::io::ErrorKind::InvalidData, error)
    }
}
