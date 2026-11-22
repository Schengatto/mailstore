use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mailstore_vault::VaultError;

use crate::error::CoreError;

const FORBIDDEN_NAME_CHARS: [char; 3] = ['/', '\\', ':'];
const RANDOM_NAME_BYTES: usize = 16;

#[derive(Debug)]
pub struct TempAttachments {
    directory: PathBuf,
    created_by_this_instance: bool,
}

impl TempAttachments {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            created_by_this_instance: false,
        }
    }

    pub fn in_os_temp_dir() -> Result<Self, CoreError> {
        let mut random = [0u8; RANDOM_NAME_BYTES];
        getrandom::fill(&mut random).map_err(|_| VaultError::RandomUnavailable)?;
        let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self::new(
            std::env::temp_dir().join(format!("mailstore-{suffix}")),
        ))
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn path_for(&mut self, file_name: &str) -> Result<PathBuf, CoreError> {
        if !is_safe_file_name(file_name) {
            return Err(CoreError::InvalidAttachmentName);
        }
        if !self.created_by_this_instance {
            create_private_directory(&self.directory)?;
            self.created_by_this_instance = true;
        }
        Ok(self.directory.join(file_name))
    }

    pub(crate) fn clear(&mut self) -> std::io::Result<()> {
        if !self.created_by_this_instance {
            return Ok(());
        }
        match fs::remove_dir_all(&self.directory) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => {
                self.created_by_this_instance = false;
                Ok(())
            }
        }
    }
}

fn create_private_directory(directory: &Path) -> std::io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(directory)
}

fn is_safe_file_name(file_name: &str) -> bool {
    !matches!(file_name, "" | "." | "..")
        && !file_name.contains(FORBIDDEN_NAME_CHARS)
        && !file_name
            .chars()
            .any(|character| character.is_ascii_control())
}
