use std::fs::File;
use std::io::{self, Read};

use mailstore_vault::{ArchiveId, BlobName, BlobReader, BlobWriter, Subkeys};

use crate::digest::MessageDigest;

#[derive(Clone, Copy)]
pub enum BlobSealing<'vault> {
    Encrypted {
        subkeys: &'vault Subkeys,
        archive_id: &'vault ArchiveId,
    },
    Plaintext,
}

impl BlobSealing<'_> {
    pub(crate) fn blob_name(&self, digest: &MessageDigest) -> BlobName {
        match self {
            Self::Encrypted { subkeys, .. } => BlobName::keyed(subkeys, digest.as_bytes()),
            Self::Plaintext => BlobName::plain(digest.as_bytes()),
        }
    }

    pub(crate) fn open_writer<'file>(
        &self,
        file: &'file mut File,
    ) -> io::Result<BlobWriter<&'file mut File>> {
        match self {
            Self::Encrypted {
                subkeys,
                archive_id,
            } => BlobWriter::encrypted(file, subkeys, archive_id),
            Self::Plaintext => BlobWriter::plaintext(file),
        }
    }

    pub(crate) fn open_reader<R: Read>(&self, input: R) -> io::Result<BlobReader<R>> {
        match self {
            Self::Encrypted {
                subkeys,
                archive_id,
            } => BlobReader::encrypted(input, subkeys, archive_id),
            Self::Plaintext => BlobReader::plaintext(input),
        }
    }
}
