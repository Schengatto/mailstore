use std::io::ErrorKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RecordFailure {
    #[error("the file could not be read ({0})")]
    Unreadable(ErrorKind),
    #[error("the file could not be written ({0})")]
    Unwritable(ErrorKind),
    #[error("the file is not a valid record")]
    Corrupt,
    #[error("the file has an unsupported version")]
    UnsupportedVersion,
}
