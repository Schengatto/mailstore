use std::io::{self, Write};

use aead_stream::EncryptorBE32;
use chacha20poly1305::aead::Payload;
use secrecy::ExposeSecret;
use zeroize::{Zeroize, Zeroizing};

use crate::archive_id::ArchiveId;
use crate::blob_header::{BlobCipher, CHUNK_PLAINTEXT_LEN, NONCE_PREFIX_LEN, associated_data};
use crate::error::VaultError;
use crate::keys::Subkeys;

pub(crate) struct ChunkSealer<W: Write> {
    out: W,
    encryptor: EncryptorBE32<BlobCipher>,
    associated_data: Vec<u8>,
    pending: Zeroizing<Vec<u8>>,
}

impl<W: Write> ChunkSealer<W> {
    pub(crate) fn new(
        out: W,
        subkeys: &Subkeys,
        archive_id: &ArchiveId,
        nonce_prefix: &[u8; NONCE_PREFIX_LEN],
    ) -> Self {
        Self {
            out,
            encryptor: EncryptorBE32::new(
                subkeys.blob_key().expose_secret().into(),
                &(*nonce_prefix).into(),
            ),
            associated_data: associated_data(archive_id),
            pending: Zeroizing::new(Vec::with_capacity(CHUNK_PLAINTEXT_LEN)),
        }
    }

    pub(crate) fn finish(self) -> io::Result<W> {
        let Self {
            mut out,
            encryptor,
            associated_data,
            pending,
        } = self;
        let sealed = encryptor
            .encrypt_last(Payload {
                msg: &pending,
                aad: &associated_data,
            })
            .map_err(|_| VaultError::BlobTooLarge)?;
        out.write_all(&sealed)?;
        out.flush()?;
        Ok(out)
    }

    fn seal_pending_chunk(&mut self) -> io::Result<()> {
        let sealed = self
            .encryptor
            .encrypt_next(Payload {
                msg: &self.pending,
                aad: &self.associated_data,
            })
            .map_err(|_| VaultError::BlobTooLarge)?;
        self.out.write_all(&sealed)?;
        self.pending.zeroize();
        Ok(())
    }
}

impl<W: Write> Write for ChunkSealer<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let accepted = (CHUNK_PLAINTEXT_LEN - self.pending.len()).min(buf.len());
        self.pending.extend_from_slice(&buf[..accepted]);
        if self.pending.len() == CHUNK_PLAINTEXT_LEN {
            self.seal_pending_chunk()?;
        }
        Ok(accepted)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
