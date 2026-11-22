use std::io::{self, Read};

use chacha20poly1305::XChaCha20Poly1305;

use crate::archive_id::ArchiveId;
use crate::error::VaultError;

pub(crate) type BlobCipher = XChaCha20Poly1305;

pub(crate) const MAGIC: [u8; 4] = *b"MSBE";
pub(crate) const FORMAT_VERSION: u8 = 1;
pub(crate) const NONCE_PREFIX_LEN: usize = 19;
pub(crate) const HEADER_LEN: usize = 5 + NONCE_PREFIX_LEN;
pub(crate) const CHUNK_PLAINTEXT_LEN: usize = 65536;
pub(crate) const TAG_LEN: usize = 16;
pub(crate) const CHUNK_CIPHERTEXT_LEN: usize = CHUNK_PLAINTEXT_LEN + TAG_LEN;
const ASSOCIATED_DATA_PREFIX: &[u8] = b"mailstore-blob/v1/";

pub(crate) fn encode_header(nonce_prefix: &[u8; NONCE_PREFIX_LEN]) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    header[..4].copy_from_slice(&MAGIC);
    header[4] = FORMAT_VERSION;
    header[5..].copy_from_slice(nonce_prefix);
    header
}

pub(crate) fn parse_header(header: &[u8]) -> Result<[u8; NONCE_PREFIX_LEN], VaultError> {
    let header: &[u8; HEADER_LEN] = header.first_chunk().ok_or(VaultError::BlobTruncated)?;
    if header[..4] != MAGIC {
        return Err(VaultError::BlobCorrupted);
    }
    if header[4] != FORMAT_VERSION {
        return Err(VaultError::UnsupportedBlobVersion(header[4]));
    }
    let mut nonce_prefix = [0u8; NONCE_PREFIX_LEN];
    nonce_prefix.copy_from_slice(&header[5..]);
    Ok(nonce_prefix)
}

pub(crate) fn associated_data(archive_id: &ArchiveId) -> Vec<u8> {
    [ASSOCIATED_DATA_PREFIX, archive_id.as_bytes()].concat()
}

pub(crate) fn fill_buffer<R: Read>(reader: &mut R, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}
