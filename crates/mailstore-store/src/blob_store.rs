use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use tempfile::{Builder, NamedTempFile};

use crate::digest::MessageDigest;
use crate::durability::{sync_directory, sync_published_entry};
use crate::error::StoreError;
use crate::hashing::HashingReader;
use crate::media_checks::{
    ensure_real_directory, open_regular_file, require_archive_root, require_real_directory,
    require_regular_file,
};
use crate::message_ref::MessageRef;
use crate::sealing::BlobSealing;
use crate::stored::Stored;
use crate::temp_files;
use crate::tombstones::Tombstones;
use crate::verified_reader::VerifiedBlobReader;

pub const BLOBS_DIR: &str = "blobs";
const SHARD_LEN: usize = 2;

pub struct BlobStore<'vault> {
    archive_root: PathBuf,
    blobs_dir: PathBuf,
    sealing: BlobSealing<'vault>,
}

impl<'vault> BlobStore<'vault> {
    pub fn new(archive_root: &Path, sealing: BlobSealing<'vault>) -> Self {
        Self {
            archive_root: archive_root.to_path_buf(),
            blobs_dir: archive_root.join(BLOBS_DIR),
            sealing,
        }
    }

    pub fn put(
        &self,
        message: impl Read,
        tombstones: &impl Tombstones,
    ) -> Result<Stored, StoreError> {
        require_archive_root(&self.archive_root)?;
        ensure_real_directory(&self.blobs_dir)?;
        let (staged, message_ref) = self.stage(message)?;
        if tombstones.contains(&message_ref.digest)? {
            return Ok(Stored::Tombstoned(message_ref));
        }
        if self.contains(&message_ref.digest)? {
            return Ok(Stored::Existing(message_ref));
        }
        self.publish(staged, message_ref)
    }

    pub fn contains(&self, digest: &MessageDigest) -> Result<bool, StoreError> {
        match self.blob_path_in_real_shard(digest)? {
            Some(blob_path) => require_regular_file(&blob_path),
            None => Ok(false),
        }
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

    fn blob_path_in_real_shard(
        &self,
        digest: &MessageDigest,
    ) -> Result<Option<PathBuf>, StoreError> {
        require_archive_root(&self.archive_root)?;
        let (shard_dir, blob_path) = self.locate(digest);
        let shard_is_real =
            require_real_directory(&self.blobs_dir)? && require_real_directory(&shard_dir)?;
        Ok(shard_is_real.then_some(blob_path))
    }

    pub fn open(
        &self,
        message: &MessageRef,
    ) -> Result<VerifiedBlobReader<'vault, File>, StoreError> {
        if !self.contains(&message.digest)? {
            return Err(io::Error::from(ErrorKind::NotFound).into());
        }
        let file = open_regular_file(&self.blob_path(&message.digest))?;
        let reader = self
            .sealing
            .open_reader(file)
            .map_err(StoreError::from_read_error)?;
        Ok(VerifiedBlobReader::new(reader, *message))
    }

    pub fn delete(
        &self,
        digest: &MessageDigest,
        tombstones: &mut impl Tombstones,
    ) -> Result<(), StoreError> {
        let blob_path = self.blob_path_in_real_shard(digest)?;
        tombstones.insert(*digest)?;
        let Some(blob_path) = blob_path else {
            return Ok(());
        };
        match fs::remove_file(blob_path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub fn sweep_temp_files(&self) -> Result<usize, StoreError> {
        require_archive_root(&self.archive_root)?;
        if !require_real_directory(&self.blobs_dir)? {
            return Ok(0);
        }
        temp_files::sweep(&self.blobs_dir)
    }

    fn stage(&self, message: impl Read) -> Result<(NamedTempFile, MessageRef), StoreError> {
        let mut temp = Builder::new()
            .prefix(temp_files::TEMP_PREFIX)
            .suffix(temp_files::TEMP_SUFFIX)
            .tempfile_in(&self.blobs_dir)?;
        let mut reader = HashingReader::new(message);
        let mut writer = self.sealing.open_writer(temp.as_file_mut())?;
        io::copy(&mut reader, &mut writer)?;
        writer.finish()?;
        temp.as_file().sync_all()?;
        let message_ref = MessageRef {
            digest: reader.digest(),
            length: reader.byte_count(),
        };
        Ok((temp, message_ref))
    }

    fn publish(&self, staged: NamedTempFile, message: MessageRef) -> Result<Stored, StoreError> {
        let (shard_dir, blob_path) = self.locate(&message.digest);
        let shard_is_new = ensure_real_directory(&shard_dir)?;
        match staged.persist_noclobber(&blob_path) {
            Ok(_) => {}
            Err(failure) if failure.error.kind() == ErrorKind::AlreadyExists => {
                return Ok(Stored::Existing(message));
            }
            Err(failure) => return Err(failure.error.into()),
        }
        sync_published_entry(&blob_path)?;
        sync_directory(&shard_dir)?;
        if shard_is_new {
            sync_directory(&self.blobs_dir)?;
        }
        Ok(Stored::New(message))
    }
}
