use crate::digest::MessageDigest;
use crate::message_ref::MessageRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    New(MessageRef),
    Existing(MessageRef),
    Tombstoned(MessageRef),
}

impl Stored {
    pub fn message_ref(&self) -> &MessageRef {
        match self {
            Self::New(message) | Self::Existing(message) | Self::Tombstoned(message) => message,
        }
    }

    pub fn digest(&self) -> &MessageDigest {
        &self.message_ref().digest
    }
}
