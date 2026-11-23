use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use tempfile::{Builder, NamedTempFile};

use crate::digest::MessageDigest;
use crate::durability::sync_directory;
use crate::error::StoreError;
use crate::hashing::HashingReader;
use crate::sealing::BlobSealing;
use crate::stored::Stored;
use crate::temp_files;
use crate::tombstones::Tombstones;
use crate::verified_reader::VerifiedBlobReader;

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

    pub fn open(&self, digest: &MessageDigest) -> Result<VerifiedBlobReader<File>, StoreError> {
        let file = File::open(self.blob_path(digest))?;
        let reader = self
            .sealing
            .open_reader(file)
            .map_err(StoreError::from_read_error)?;
        Ok(VerifiedBlobReader::new(reader, *digest))
    }

    pub fn delete(
        &self,
        digest: &MessageDigest,
        tombstones: &mut impl Tombstones,
    ) -> Result<(), StoreError> {
        tombstones.insert(*digest)?;
        match fs::remove_file(self.blob_path(digest)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub fn sweep_temp_files(&self) -> Result<usize, StoreError> {
        temp_files::sweep(&self.blobs_dir)
    }

    fn stage(&self, message: impl Read) -> Result<(NamedTempFile, MessageDigest), StoreError> {
        let mut temp = Builder::new()
            .prefix(temp_files::TEMP_PREFIX)
            .suffix(temp_files::TEMP_SUFFIX)
            .tempfile_in(&self.blobs_dir)?;
        let mut reader = HashingReader::new(message);
        let mut writer = self.sealing.open_writer(temp.as_file_mut())?;
        io::copy(&mut reader, &mut writer)?;
        writer.finish()?;
        temp.as_file().sync_all()?;
        Ok((temp, reader.digest()))
    }

    fn publish(&self, staged: NamedTempFile, digest: MessageDigest) -> Result<Stored, StoreError> {
        let (shard_dir, blob_path) = self.locate(&digest);
        let shard_is_new = !shard_dir.try_exists()?;
        fs::create_dir_all(&shard_dir)?;
        match staged.persist_noclobber(&blob_path) {
            Ok(_) => {}
            Err(failure) if failure.error.kind() == ErrorKind::AlreadyExists => {
                return Ok(Stored::Existing(digest));
            }
            Err(failure) => return Err(failure.error.into()),
        }
        sync_directory(&shard_dir)?;
        if shard_is_new {
            sync_directory(&self.blobs_dir)?;
        }
        Ok(Stored::New(digest))
    }
}
