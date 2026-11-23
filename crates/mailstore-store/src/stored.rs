use crate::digest::MessageDigest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    New(MessageDigest),
    Existing(MessageDigest),
    Tombstoned(MessageDigest),
}

impl Stored {
    pub fn digest(&self) -> &MessageDigest {
        match self {
            Self::New(digest) | Self::Existing(digest) | Self::Tombstoned(digest) => digest,
        }
    }
}
