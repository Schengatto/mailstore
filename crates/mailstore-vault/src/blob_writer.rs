use std::io::{self, Write};

use zstd::stream::write::Encoder;

use crate::archive_id::ArchiveId;
use crate::blob_header::{NONCE_PREFIX_LEN, encode_header};
use crate::chunk_sealer::ChunkSealer;
use crate::keys::Subkeys;
use crate::random::random_bytes;

const COMPRESSION_LEVEL: i32 = 3;

enum WriterInner<W: Write> {
    Encrypted(Encoder<'static, ChunkSealer<W>>),
    Plaintext(Encoder<'static, W>),
}

pub struct BlobWriter<W: Write> {
    inner: WriterInner<W>,
}

impl<W: Write> BlobWriter<W> {
    pub fn encrypted(mut out: W, subkeys: &Subkeys, archive_id: &ArchiveId) -> io::Result<Self> {
        let nonce_prefix = random_bytes::<NONCE_PREFIX_LEN>()?;
        out.write_all(&encode_header(&nonce_prefix))?;
        let sealer = ChunkSealer::new(out, subkeys, archive_id, &nonce_prefix);
        let encoder = Encoder::new(sealer, COMPRESSION_LEVEL)?;
        Ok(Self {
            inner: WriterInner::Encrypted(encoder),
        })
    }

    pub fn plaintext(out: W) -> io::Result<Self> {
        Ok(Self {
            inner: WriterInner::Plaintext(Encoder::new(out, COMPRESSION_LEVEL)?),
        })
    }

    pub fn finish(self) -> io::Result<W> {
        match self.inner {
            WriterInner::Encrypted(encoder) => encoder.finish()?.finish(),
            WriterInner::Plaintext(encoder) => encoder.finish(),
        }
    }
}

impl<W: Write> Write for BlobWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.inner {
            WriterInner::Encrypted(encoder) => encoder.write(buf),
            WriterInner::Plaintext(encoder) => encoder.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.inner {
            WriterInner::Encrypted(encoder) => encoder.flush(),
            WriterInner::Plaintext(encoder) => encoder.flush(),
        }
    }
}
