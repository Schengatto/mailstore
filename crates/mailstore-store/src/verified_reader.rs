use std::io::{self, Read};
use std::marker::PhantomData;

use mailstore_vault::{BlobReader, Subkeys};

use crate::error::StoreError;
use crate::hashing::HashingReader;
use crate::message_ref::MessageRef;

pub struct VerifiedBlobReader<'vault, R: Read> {
    inner: HashingReader<BlobReader<R>>,
    expected: MessageRef,
    vault_borrow: PhantomData<&'vault Subkeys>,
}

impl<R: Read> VerifiedBlobReader<'_, R> {
    pub(crate) fn new(reader: BlobReader<R>, expected: MessageRef) -> Self {
        Self {
            inner: HashingReader::new(reader),
            expected,
            vault_borrow: PhantomData,
        }
    }

    fn mismatch() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, StoreError::DigestMismatch)
    }

    fn is_complete_and_intact(&self) -> bool {
        self.inner.byte_count() == self.expected.length
            && self.inner.digest() == self.expected.digest
    }
}

impl<R: Read> Read for VerifiedBlobReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let remaining = self.expected.length.saturating_sub(self.inner.byte_count());
        let window = usize::try_from(remaining.saturating_add(1)).unwrap_or(usize::MAX);
        let capped_len = buffer.len().min(window);
        let read_len = self.inner.read(&mut buffer[..capped_len])?;
        if self.inner.byte_count() > self.expected.length {
            return Err(Self::mismatch());
        }
        if read_len == 0 && !self.is_complete_and_intact() {
            return Err(Self::mismatch());
        }
        Ok(read_len)
    }
}
