use std::io::{self, Read};

use mailstore_vault::BlobReader;

use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::hashing::HashingReader;

pub struct VerifiedBlobReader<R: Read> {
    inner: HashingReader<BlobReader<R>>,
    expected: MessageDigest,
}

impl<R: Read> VerifiedBlobReader<R> {
    pub(crate) fn new(reader: BlobReader<R>, expected: MessageDigest) -> Self {
        Self {
            inner: HashingReader::new(reader),
            expected,
        }
    }
}

impl<R: Read> Read for VerifiedBlobReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read_len = self.inner.read(buffer)?;
        if read_len == 0 && !buffer.is_empty() && self.inner.digest() != self.expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                StoreError::DigestMismatch,
            ));
        }
        Ok(read_len)
    }
}
