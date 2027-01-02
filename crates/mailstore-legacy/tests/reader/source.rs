use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mailstore_legacy::LegacyDataDir;
use sha2::{Digest, Sha256};

use crate::support::{copy_of, master_password};

type Listing = BTreeMap<PathBuf, (SystemTime, Option<Vec<u8>>)>;

#[cfg(test)]
fn record(directory: &Path, listing: &mut Listing) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let metadata = fs::metadata(&path).unwrap();
        let digest = metadata
            .is_file()
            .then(|| Sha256::digest(fs::read(&path).unwrap()).to_vec());
        listing.insert(path.clone(), (metadata.modified().unwrap(), digest));
        if metadata.is_dir() {
            record(&path, listing);
        }
    }
}

#[cfg(test)]
fn snapshot_of(directory: &Path) -> Listing {
    let mut listing = Listing::new();
    record(directory, &mut listing);
    listing
}

#[cfg(test)]
fn read_everything(data_dir: &Path) {
    let data_dir = LegacyDataDir::open(data_dir).unwrap();
    data_dir.credentials(Some(&master_password())).unwrap();
    for name in data_dir.archive_names().unwrap() {
        let archive = data_dir.open_archive(&name).unwrap();
        archive.accounts().unwrap();
        archive.folders().unwrap();
        archive.placements().unwrap();
        archive.tombstones().unwrap();
        for message in archive.messages().unwrap() {
            archive.read_message(&message.content_hash).unwrap();
        }
    }
}

#[test]
fn reading_leaves_the_source_folder_untouched() {
    for name in ["clean", "wal", "encrypted"] {
        let data = copy_of(name);
        let before = snapshot_of(data.path());
        read_everything(data.path());
        let after = snapshot_of(data.path());
        assert_eq!(before, after, "{name}");
        let has_shared_memory = after
            .keys()
            .any(|path| path.to_string_lossy().ends_with("-shm"));
        assert!(!has_shared_memory, "{name}");
    }
}
