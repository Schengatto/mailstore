use std::io::{self, Read};

use sha2::{Digest, Sha256};

use crate::digest::MessageDigest;

pub(crate) struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
    byte_count: u64,
}

impl<R: Read> HashingReader<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            byte_count: 0,
        }
    }

    pub(crate) fn digest(&self) -> MessageDigest {
        MessageDigest::from_bytes(self.hasher.clone().finalize().into())
    }

    pub(crate) fn byte_count(&self) -> u64 {
        self.byte_count
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read_len = self.inner.read(buffer)?;
        self.hasher.update(&buffer[..read_len]);
        self.byte_count += read_len as u64;
        Ok(read_len)
    }
}
