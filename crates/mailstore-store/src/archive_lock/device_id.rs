use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;

use crate::error::StoreError;

const ID_BYTES: usize = 16;
const MAX_FILE_BYTES: u64 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceId([u8; ID_BYTES]);

enum StoredId {
    Valid(DeviceId),
    Missing,
    Invalid,
}

impl DeviceId {
    pub fn generate() -> Result<Self, StoreError> {
        random_bytes().map(Self)
    }

    pub fn to_hex(&self) -> String {
        base16ct::lower::encode_string(&self.0)
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        decode_hex_id(hex).map(Self)
    }

    pub fn load_or_create(path: &Path) -> Result<Self, StoreError> {
        match read_stored_id(path)? {
            StoredId::Valid(id) => Ok(id),
            StoredId::Missing => create_or_reread(path),
            StoredId::Invalid => write_id(path, OpenOptions::new().create(true).truncate(true)),
        }
    }
}

pub(crate) fn random_bytes() -> Result<[u8; ID_BYTES], StoreError> {
    let mut bytes = [0u8; ID_BYTES];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}

pub(crate) fn decode_hex_id(hex: &str) -> Option<[u8; ID_BYTES]> {
    if hex.len() != ID_BYTES * 2 {
        return None;
    }
    base16ct::mixed::decode_vec(hex).ok()?.try_into().ok()
}

fn create_or_reread(path: &Path) -> Result<DeviceId, StoreError> {
    match write_id(path, OpenOptions::new().create_new(true)) {
        Err(StoreError::Io(error)) if error.kind() == ErrorKind::AlreadyExists => {
            match read_stored_id(path)? {
                StoredId::Valid(id) => Ok(id),
                _ => write_id(path, OpenOptions::new().create(true).truncate(true)),
            }
        }
        outcome => outcome,
    }
}

fn write_id(path: &Path, options: &mut OpenOptions) -> Result<DeviceId, StoreError> {
    let id = DeviceId::generate()?;
    let mut file = options.write(true).open(path)?;
    file.write_all(format!("{}\n", id.to_hex()).as_bytes())?;
    file.sync_all()?;
    Ok(id)
}

fn read_stored_id(path: &Path) -> Result<StoredId, StoreError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(StoredId::Missing),
        Err(error) => return Err(error.into()),
    };
    let mut content = Vec::new();
    file.take(MAX_FILE_BYTES).read_to_end(&mut content)?;
    let parsed = std::str::from_utf8(&content)
        .ok()
        .and_then(|text| DeviceId::from_hex(text.trim()));
    Ok(parsed.map_or(StoredId::Invalid, StoredId::Valid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_in_lowercase() {
        let id = DeviceId::generate().unwrap();
        assert_eq!(id.to_hex().len(), 32);
        assert_eq!(DeviceId::from_hex(&id.to_hex()), Some(id));
        assert_eq!(DeviceId::from_hex(&id.to_hex().to_uppercase()), Some(id));
    }

    #[test]
    fn from_hex_rejects_malformed_text() {
        assert_eq!(DeviceId::from_hex(""), None);
        assert_eq!(DeviceId::from_hex(&"a".repeat(31)), None);
        assert_eq!(DeviceId::from_hex(&"a".repeat(33)), None);
        assert_eq!(DeviceId::from_hex(&"g".repeat(32)), None);
    }

    #[test]
    fn generated_ids_differ() {
        assert_ne!(DeviceId::generate().unwrap(), DeviceId::generate().unwrap());
    }

    #[test]
    fn missing_file_reads_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let stored = read_stored_id(&dir.path().join("absent")).unwrap();
        assert!(matches!(stored, StoredId::Missing));
    }

    #[test]
    fn existing_file_is_reread_after_create_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device-id");
        let first = create_or_reread(&path).unwrap();
        assert_eq!(create_or_reread(&path).unwrap(), first);
    }
}
