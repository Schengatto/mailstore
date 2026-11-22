use std::io::{self, BufReader, Read};

use zstd::stream::read::Decoder;

use crate::archive_id::ArchiveId;
use crate::blob_header::{HEADER_LEN, fill_buffer, parse_header};
use crate::chunk_opener::ChunkOpener;
use crate::error::VaultError;
use crate::keys::Subkeys;

enum ReaderInner<R: Read> {
    Encrypted(Decoder<'static, ChunkOpener<R>>),
    Plaintext(Decoder<'static, BufReader<R>>),
}

pub struct BlobReader<R: Read> {
    inner: ReaderInner<R>,
}

impl<R: Read> BlobReader<R> {
    pub fn encrypted(mut input: R, subkeys: &Subkeys, archive_id: &ArchiveId) -> io::Result<Self> {
        let mut header = [0u8; HEADER_LEN];
        let filled = fill_buffer(&mut input, &mut header)?;
        let nonce_prefix = parse_header(&header[..filled])?;
        let opener = ChunkOpener::new(input, subkeys, archive_id, &nonce_prefix);
        Ok(Self {
            inner: ReaderInner::Encrypted(Decoder::with_buffer(opener)?),
        })
    }

    pub fn plaintext(input: R) -> io::Result<Self> {
        Ok(Self {
            inner: ReaderInner::Plaintext(Decoder::new(input)?),
        })
    }
}

fn read_verified<R: Read>(
    decoder: &mut Decoder<'static, ChunkOpener<R>>,
    buf: &mut [u8],
) -> io::Result<usize> {
    let count = decoder.read(buf)?;
    if count > 0 || buf.is_empty() {
        return Ok(count);
    }
    io::copy(decoder.get_mut(), &mut io::sink())?;
    if decoder.get_ref().last_chunk_verified() {
        Ok(0)
    } else {
        Err(VaultError::BlobTruncated.into())
    }
}

impl<R: Read> Read for BlobReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match &mut self.inner {
            ReaderInner::Encrypted(decoder) => read_verified(decoder, buf),
            ReaderInner::Plaintext(decoder) => decoder.read(buf),
        }
    }
}
