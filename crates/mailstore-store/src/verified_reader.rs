use std::io::{self, Read};
use std::marker::PhantomData;

use mailstore_vault::{BlobReader, Subkeys};

use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::hashing::HashingReader;

pub struct VerifiedBlobReader<'vault, R: Read> {
    inner: HashingReader<BlobReader<R>>,
    expected: MessageDigest,
    vault_borrow: PhantomData<&'vault Subkeys>,
}

impl<R: Read> VerifiedBlobReader<'_, R> {
    pub(crate) fn new(reader: BlobReader<R>, expected: MessageDigest) -> Self {
        Self {
            inner: HashingReader::new(reader),
            expected,
            vault_borrow: PhantomData,
        }
    }
}

impl<R: Read> Read for VerifiedBlobReader<'_, R> {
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
