use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::instance_lock::LOCK_EXTENSION;
use super::{DIRECTORY_PREFIX, TempAttachments};

impl TempAttachments {
    pub fn sweep_stale(base: &Path, min_age: Duration) -> io::Result<usize> {
        let mut removed = 0;
        for entry in fs::read_dir(base)? {
            let entry = entry?;
            if is_lock_candidate(&entry, min_age) && sweep_one(&entry.path()) {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn is_lock_candidate(entry: &fs::DirEntry, min_age: Duration) -> bool {
    let name = entry.file_name();
    let Some(name) = name.to_str() else {
        return false;
    };
    let suffix = format!(".{LOCK_EXTENSION}");
    let is_lock_name = name.starts_with(DIRECTORY_PREFIX)
        && name.ends_with(&suffix)
        && name.len() > DIRECTORY_PREFIX.len() + suffix.len();
    is_lock_name
        && entry.file_type().is_ok_and(|kind| kind.is_file())
        && entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| age_of(modified) >= min_age)
}

fn age_of(modified: SystemTime) -> Duration {
    SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default()
}

fn sweep_one(lock_path: &Path) -> bool {
    let Ok(file) = OpenOptions::new().read(true).write(true).open(lock_path) else {
        return false;
    };
    if file.try_lock().is_err() {
        return false;
    }
    let directory = lock_path.with_extension("");
    let removed_directory = fs::symlink_metadata(&directory)
        .is_ok_and(|metadata| metadata.is_dir() && fs::remove_dir_all(&directory).is_ok());
    let directory_gone = removed_directory || fs::symlink_metadata(&directory).is_err();
    drop(file);
    if directory_gone {
        let _ = fs::remove_file(lock_path);
    }
    removed_directory
}
