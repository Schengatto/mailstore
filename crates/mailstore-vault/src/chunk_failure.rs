use std::io;

use crate::error::VaultError;

pub(crate) enum Failure {
    Corrupted,
    Truncated,
    Io(io::Error),
}

impl Failure {
    pub(crate) fn replayable(&self) -> Self {
        match self {
            Failure::Corrupted => Failure::Corrupted,
            Failure::Truncated => Failure::Truncated,
            Failure::Io(error) => Failure::Io(error.kind().into()),
        }
    }

    pub(crate) fn into_error(self) -> io::Error {
        match self {
            Failure::Corrupted => VaultError::BlobCorrupted.into(),
            Failure::Truncated => VaultError::BlobTruncated.into(),
            Failure::Io(error) => error,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure::Io(error)
    }
}
