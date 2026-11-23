use std::collections::HashSet;

use crate::digest::MessageDigest;
use crate::error::StoreError;

pub trait Tombstones {
    fn contains(&self, digest: &MessageDigest) -> Result<bool, StoreError>;
    fn insert(&mut self, digest: MessageDigest) -> Result<(), StoreError>;
}

#[derive(Default)]
pub struct MemoryTombstones {
    digests: HashSet<MessageDigest>,
}

impl Tombstones for MemoryTombstones {
    fn contains(&self, digest: &MessageDigest) -> Result<bool, StoreError> {
        Ok(self.digests.contains(digest))
    }

    fn insert(&mut self, digest: MessageDigest) -> Result<(), StoreError> {
        self.digests.insert(digest);
        Ok(())
    }
}
