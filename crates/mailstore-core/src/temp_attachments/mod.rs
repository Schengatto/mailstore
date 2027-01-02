use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::CoreError;
use instance_lock::{InstanceLock, lock_path_for};

mod instance_lock;
mod sweep;

const FORBIDDEN_NAME_CHARS: [char; 3] = ['/', '\\', ':'];
const RANDOM_NAME_BYTES: usize = 16;
const NAME_ATTEMPTS: usize = 8;
const DIRECTORY_PREFIX: &str = "mailstore-";

#[derive(Debug)]
enum Placement {
    Fixed,
    RandomUnder(PathBuf),
}

#[derive(Debug)]
pub struct TempAttachments {
    placement: Placement,
    directory: PathBuf,
    instance_lock: Option<InstanceLock>,
}

impl TempAttachments {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            placement: Placement::Fixed,
            directory,
            instance_lock: None,
        }
    }

    pub fn in_os_temp_dir() -> Result<Self, CoreError> {
        let base = std::env::temp_dir();
        let directory = random_directory(&base)?;
        Ok(Self {
            placement: Placement::RandomUnder(base),
            directory,
            instance_lock: None,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn path_for(&mut self, file_name: &str) -> Result<PathBuf, CoreError> {
        if !is_safe_file_name(file_name) {
            return Err(CoreError::InvalidAttachmentName);
        }
        if self.instance_lock.is_none() {
            self.create_directory()?;
        }
        Ok(self.directory.join(file_name))
    }

    pub(crate) fn clear(&mut self) -> std::io::Result<()> {
        if self.instance_lock.is_none() {
            return Ok(());
        }
        match fs::remove_dir_all(&self.directory) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => {
                if let Some(instance_lock) = self.instance_lock.take() {
                    instance_lock.release();
                }
                Ok(())
            }
        }
    }

    fn create_directory(&mut self) -> std::io::Result<()> {
        let attempts = match self.placement {
            Placement::Fixed => 1,
            Placement::RandomUnder(_) => NAME_ATTEMPTS,
        };
        let mut failure = ErrorKind::AlreadyExists.into();
        for _ in 0..attempts {
            if let Placement::RandomUnder(base) = &self.placement {
                self.directory = random_directory(base)?;
            }
            match create_locked_directory(&self.directory) {
                Ok(instance_lock) => {
                    self.instance_lock = Some(instance_lock);
                    return Ok(());
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => failure = error,
                Err(error) => return Err(error),
            }
        }
        Err(failure)
    }
}

fn random_directory(base: &Path) -> std::io::Result<PathBuf> {
    let mut random = [0u8; RANDOM_NAME_BYTES];
    getrandom::fill(&mut random).map_err(std::io::Error::other)?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(base.join(format!("{DIRECTORY_PREFIX}{suffix}")))
}

fn create_locked_directory(directory: &Path) -> std::io::Result<InstanceLock> {
    let instance_lock = InstanceLock::acquire(lock_path_for(directory))?;
    match create_private_directory(directory) {
        Ok(()) => Ok(instance_lock),
        Err(error) => {
            instance_lock.release();
            Err(error)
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
