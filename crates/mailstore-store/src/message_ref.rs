use crate::digest::MessageDigest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageRef {
    pub digest: MessageDigest,
    pub length: u64,
}
