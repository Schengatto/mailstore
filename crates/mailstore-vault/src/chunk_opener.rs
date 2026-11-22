use std::io::{self, BufRead, Read};

use aead_stream::DecryptorBE32;
use chacha20poly1305::aead::Payload;
use secrecy::ExposeSecret;
use zeroize::Zeroizing;

use crate::archive_id::ArchiveId;
use crate::blob_header::{
    BlobCipher, CHUNK_CIPHERTEXT_LEN, NONCE_PREFIX_LEN, TAG_LEN, associated_data, fill_buffer,
};
use crate::error::VaultError;
use crate::keys::Subkeys;

pub(crate) struct ChunkOpener<R: Read> {
    input: R,
    decryptor: Option<DecryptorBE32<BlobCipher>>,
    associated_data: Vec<u8>,
    ciphertext: Vec<u8>,
    plaintext: Zeroizing<Vec<u8>>,
    cursor: usize,
}

impl<R: Read> ChunkOpener<R> {
    pub(crate) fn new(
        input: R,
        subkeys: &Subkeys,
        archive_id: &ArchiveId,
        nonce_prefix: &[u8; NONCE_PREFIX_LEN],
    ) -> Self {
        Self {
            input,
            decryptor: Some(DecryptorBE32::new(
                subkeys.blob_key().expose_secret().into(),
                &(*nonce_prefix).into(),
            )),
            associated_data: associated_data(archive_id),
            ciphertext: vec![0; CHUNK_CIPHERTEXT_LEN],
            plaintext: Zeroizing::new(Vec::new()),
            cursor: 0,
        }
    }

    pub(crate) fn last_chunk_verified(&self) -> bool {
        self.decryptor.is_none()
    }

    fn load_next_chunk(&mut self) -> io::Result<()> {
        let filled = fill_buffer(&mut self.input, &mut self.ciphertext)?;
        match filled {
            CHUNK_CIPHERTEXT_LEN => self.open_next_chunk(),
            0 => Err(VaultError::BlobTruncated.into()),
            1..TAG_LEN => Err(VaultError::BlobCorrupted.into()),
            _ => self.open_last_chunk(filled),
        }
    }

    fn open_next_chunk(&mut self) -> io::Result<()> {
        let decryptor = self.decryptor.as_mut().ok_or(VaultError::BlobCorrupted)?;
        let opened = decryptor
            .decrypt_next(Payload {
                msg: &self.ciphertext,
                aad: &self.associated_data,
            })
            .map_err(|_| VaultError::BlobCorrupted)?;
        self.replace_plaintext(opened);
        Ok(())
    }

    fn open_last_chunk(&mut self, filled: usize) -> io::Result<()> {
        let decryptor = self.decryptor.take().ok_or(VaultError::BlobCorrupted)?;
        let opened = decryptor
            .decrypt_last(Payload {
                msg: &self.ciphertext[..filled],
                aad: &self.associated_data,
            })
            .map_err(|_| VaultError::BlobCorrupted)?;
        self.replace_plaintext(opened);
        let mut probe = [0u8; 1];
        if fill_buffer(&mut self.input, &mut probe)? != 0 {
            return Err(VaultError::BlobCorrupted.into());
        }
        Ok(())
    }

    fn replace_plaintext(&mut self, opened: Vec<u8>) {
        self.plaintext = Zeroizing::new(opened);
        self.cursor = 0;
    }
}

impl<R: Read> BufRead for ChunkOpener<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.cursor == self.plaintext.len() && !self.last_chunk_verified() {
            self.load_next_chunk()?;
        }
        Ok(&self.plaintext[self.cursor..])
    }

    fn consume(&mut self, amount: usize) {
        self.cursor = (self.cursor + amount).min(self.plaintext.len());
    }
}

impl<R: Read> Read for ChunkOpener<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let count = available.len().min(buf.len());
        buf[..count].copy_from_slice(&available[..count]);
        self.consume(count);
        Ok(count)
    }
}
