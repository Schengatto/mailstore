use std::io::{self, BufRead, Read};
use std::mem;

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

#[derive(Clone, Copy)]
enum Failure {
    Corrupted,
    Truncated,
    Io(io::ErrorKind),
}

impl Failure {
    fn to_error(self) -> io::Error {
        match self {
            Failure::Corrupted => VaultError::BlobCorrupted.into(),
            Failure::Truncated => VaultError::BlobTruncated.into(),
            Failure::Io(kind) => kind.into(),
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure::Io(error.kind())
    }
}

enum OpenerState {
    Reading(DecryptorBE32<BlobCipher>),
    Verified,
    Failed(Failure),
}

pub(crate) struct ChunkOpener<R: Read> {
    input: R,
    state: OpenerState,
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
            state: OpenerState::Reading(DecryptorBE32::new(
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
        matches!(self.state, OpenerState::Verified)
    }

    fn advance(&mut self) -> io::Result<()> {
        match mem::replace(&mut self.state, OpenerState::Verified) {
            OpenerState::Reading(decryptor) => match self.load_next_chunk(decryptor) {
                Ok(state) => {
                    self.state = state;
                    Ok(())
                }
                Err(failure) => self.fail(failure),
            },
            OpenerState::Verified => Ok(()),
            OpenerState::Failed(failure) => self.fail(failure),
        }
    }

    fn fail(&mut self, failure: Failure) -> io::Result<()> {
        self.state = OpenerState::Failed(failure);
        Err(failure.to_error())
    }

    fn load_next_chunk(
        &mut self,
        decryptor: DecryptorBE32<BlobCipher>,
    ) -> Result<OpenerState, Failure> {
        let filled = fill_buffer(&mut self.input, &mut self.ciphertext)?;
        match filled {
            CHUNK_CIPHERTEXT_LEN => self.open_next_chunk(decryptor),
            0 => Err(Failure::Truncated),
            1..TAG_LEN => Err(Failure::Corrupted),
            _ => self.open_last_chunk(decryptor, filled),
        }
    }

    fn open_next_chunk(
        &mut self,
        mut decryptor: DecryptorBE32<BlobCipher>,
    ) -> Result<OpenerState, Failure> {
        let opened = Zeroizing::new(
            decryptor
                .decrypt_next(Payload {
                    msg: &self.ciphertext,
                    aad: &self.associated_data,
                })
                .map_err(|_| Failure::Corrupted)?,
        );
        self.replace_plaintext(opened);
        Ok(OpenerState::Reading(decryptor))
    }

    fn open_last_chunk(
        &mut self,
        decryptor: DecryptorBE32<BlobCipher>,
        filled: usize,
    ) -> Result<OpenerState, Failure> {
        let opened = Zeroizing::new(
            decryptor
                .decrypt_last(Payload {
                    msg: &self.ciphertext[..filled],
                    aad: &self.associated_data,
                })
                .map_err(|_| Failure::Corrupted)?,
        );
        let mut probe = [0u8; 1];
        if fill_buffer(&mut self.input, &mut probe)? != 0 {
            return Err(Failure::Corrupted);
        }
        self.replace_plaintext(opened);
        Ok(OpenerState::Verified)
    }

    fn replace_plaintext(&mut self, opened: Zeroizing<Vec<u8>>) {
        self.plaintext = opened;
        self.cursor = 0;
    }
}

impl<R: Read> BufRead for ChunkOpener<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.cursor == self.plaintext.len() {
            self.advance()?;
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
