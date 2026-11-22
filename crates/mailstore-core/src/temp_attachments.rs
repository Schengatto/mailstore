use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::CoreError;

const FORBIDDEN_NAME_CHARS: [char; 4] = ['/', '\\', ':', '\0'];

#[derive(Debug)]
pub struct TempAttachments {
    directory: PathBuf,
}

impl TempAttachments {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn path_for(&self, file_name: &str) -> Result<PathBuf, CoreError> {
        if !is_safe_file_name(file_name) {
            return Err(CoreError::InvalidAttachmentName);
        }
        fs::create_dir_all(&self.directory)?;
        Ok(self.directory.join(file_name))
    }

    pub(crate) fn clear(&self) -> std::io::Result<()> {
        match fs::remove_dir_all(&self.directory) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

fn is_safe_file_name(file_name: &str) -> bool {
    !matches!(file_name, "" | "." | "..")
        && !file_name.contains(FORBIDDEN_NAME_CHARS)
        && !file_name
            .chars()
            .any(|character| character.is_ascii_control())
}
