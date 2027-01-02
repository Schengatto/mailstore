use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub(super) const LOCK_EXTENSION: &str = "lock";

#[derive(Debug)]
pub(super) struct InstanceLock {
    file: File,
    path: PathBuf,
}

pub(super) fn lock_path_for(directory: &Path) -> PathBuf {
    let mut name = directory.as_os_str().to_owned();
    name.push(format!(".{LOCK_EXTENSION}"));
    PathBuf::from(name)
}

impl InstanceLock {
    pub(super) fn acquire(path: PathBuf) -> io::Result<Self> {
        let file = create_private_file(&path)?;
        if let Err(error) = file.try_lock() {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(match error {
                TryLockError::Error(error) => error,
                TryLockError::WouldBlock => ErrorKind::WouldBlock.into(),
            });
        }
        Ok(Self { file, path })
    }

    pub(super) fn release(self) {
        drop(self.file);
        let _ = fs::remove_file(&self.path);
    }
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
