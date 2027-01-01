use std::fs;
use std::path::PathBuf;

use secrecy::SecretString;

use crate::catalog::LegacyArchive;
use crate::credentials::{LegacyCredential, read_credentials};
use crate::error::LegacyError;
use crate::media::{real_directory_exists, regular_file_exists};
use crate::snapshot::CATALOG_FILE;

const ARCHIVES_DIR: &str = "archives";

#[derive(Debug)]
pub struct LegacyDataDir {
    root: PathBuf,
}

impl LegacyDataDir {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, LegacyError> {
        let root = root.into();
        if fs::metadata(&root).is_ok_and(|metadata| metadata.is_dir()) {
            Ok(Self { root })
        } else {
            Err(LegacyError::DataDirUnavailable)
        }
    }

    pub fn archive_names(&self) -> Result<Vec<String>, LegacyError> {
        let archives = self.root.join(ARCHIVES_DIR);
        if !real_directory_exists(&archives)? {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(archives)? {
            let name = entry?.file_name().into_string().unwrap_or_default();
            if is_archive_name(&name) && self.is_listable(&name)? {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn open_archive(&self, name: &str) -> Result<LegacyArchive, LegacyError> {
        if !is_archive_name(name) {
            return Err(LegacyError::InvalidArchiveName);
        }
        let archive_dir = self.archive_dir(name)?;
        LegacyArchive::open(archive_dir.ok_or(LegacyError::ArchiveNotFound)?)
    }

    pub fn credentials(
        &self,
        password: Option<&SecretString>,
    ) -> Result<Vec<LegacyCredential>, LegacyError> {
        read_credentials(&self.root, password)
    }

    fn archive_dir(&self, name: &str) -> Result<Option<PathBuf>, LegacyError> {
        let archives = self.root.join(ARCHIVES_DIR);
        let archive = archives.join(name);
        let holds_catalog = real_directory_exists(&archives)?
            && real_directory_exists(&archive)?
            && regular_file_exists(&archive.join(CATALOG_FILE))?;
        Ok(holds_catalog.then_some(archive))
    }

    fn is_listable(&self, name: &str) -> Result<bool, LegacyError> {
        match self.archive_dir(name) {
            Ok(archive_dir) => Ok(archive_dir.is_some()),
            Err(LegacyError::UnexpectedEntry) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

fn is_archive_name(name: &str) -> bool {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    !name.is_empty() && name.bytes().all(is_allowed)
}
