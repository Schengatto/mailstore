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
}
