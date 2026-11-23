use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use tempfile::{Builder, NamedTempFile};

use crate::digest::MessageDigest;
use crate::error::StoreError;
use crate::hashing::HashingReader;
use crate::sealing::BlobSealing;
use crate::stored::Stored;
use crate::tombstones::Tombstones;

const BLOBS_DIR: &str = "blobs";
const SHARD_LEN: usize = 2;

pub struct BlobStore<'vault> {
    blobs_dir: PathBuf,
    sealing: BlobSealing<'vault>,
}

impl<'vault> BlobStore<'vault> {
    pub fn new(archive_root: &Path, sealing: BlobSealing<'vault>) -> Self {
        Self {
            blobs_dir: archive_root.join(BLOBS_DIR),
            sealing,
        }
    }

    pub fn put(
        &self,
        message: impl Read,
        tombstones: &impl Tombstones,
    ) -> Result<Stored, StoreError> {
        fs::create_dir_all(&self.blobs_dir)?;
        let (staged, digest) = self.stage(message)?;
        if tombstones.contains(&digest)? {
            return Ok(Stored::Tombstoned(digest));
        }
        if self.contains(&digest)? {
            return Ok(Stored::Existing(digest));
        }
        self.publish(staged, digest)
    }

    pub fn contains(&self, digest: &MessageDigest) -> Result<bool, StoreError> {
        Ok(self.blob_path(digest).try_exists()?)
    }

    pub(crate) fn blob_path(&self, digest: &MessageDigest) -> PathBuf {
        self.locate(digest).1
    }

    fn locate(&self, digest: &MessageDigest) -> (PathBuf, PathBuf) {
        let name = self.sealing.blob_name(digest);
        let name = name.as_str();
        let shard_dir = self.blobs_dir.join(&name[..SHARD_LEN]);
        let blob_path = shard_dir.join(format!("{name}.msb"));
        (shard_dir, blob_path)
    }

    fn stage(&self, message: impl Read) -> Result<(NamedTempFile, MessageDigest), StoreError> {
        let mut temp = Builder::new()
            .prefix("tmp-")
            .suffix(".partial")
            .tempfile_in(&self.blobs_dir)?;
        let mut reader = HashingReader::new(message);
        let mut writer = self.sealing.open_writer(temp.as_file_mut())?;
        io::copy(&mut reader, &mut writer)?;
        writer.finish()?;
        temp.as_file().sync_all()?;
        Ok((temp, reader.into_digest()))
    }

    fn publish(&self, staged: NamedTempFile, digest: MessageDigest) -> Result<Stored, StoreError> {
        let (shard_dir, blob_path) = self.locate(&digest);
        fs::create_dir_all(&shard_dir)?;
        match staged.persist_noclobber(&blob_path) {
            Ok(_) => {}
            Err(failure) if failure.error.kind() == ErrorKind::AlreadyExists => {
                return Ok(Stored::Existing(digest));
            }
            Err(failure) => return Err(failure.error.into()),
        }
        sync_directory(&shard_dir)?;
        Ok(Stored::New(digest))
    }
}

#[cfg(unix)]
fn sync_directory(directory: &Path) -> io::Result<()> {
    fs::File::open(directory)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_directory: &Path) -> io::Result<()> {
    Ok(())
}
