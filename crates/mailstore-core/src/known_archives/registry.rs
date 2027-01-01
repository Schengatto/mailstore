use std::io::ErrorKind;

use mailstore_vault::ArchiveId;
use serde::{Deserialize, Serialize};

use super::RecordFailure;

const REGISTRY_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KnownArchive {
    root: String,
    archive_id: ArchiveId,
}

impl KnownArchive {
    pub(super) fn new(root: &str, archive_id: ArchiveId) -> Self {
        Self {
            root: root.to_owned(),
            archive_id,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registry {
    version: u32,
    archives: Vec<KnownArchive>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            version: REGISTRY_VERSION,
            archives: Vec::new(),
        }
    }
}

impl Registry {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, RecordFailure> {
        let registry: Self = serde_json::from_slice(bytes).map_err(|_| RecordFailure::Corrupt)?;
        if registry.version == REGISTRY_VERSION {
            Ok(registry)
        } else {
            Err(RecordFailure::UnsupportedVersion)
        }
    }

    pub(super) fn to_json(&self) -> Result<Vec<u8>, RecordFailure> {
        serde_json::to_vec_pretty(self)
            .map_err(|_| RecordFailure::Unwritable(ErrorKind::InvalidData))
    }

    pub(super) fn pins(&self, root: &str, archive_id: &ArchiveId) -> bool {
        self.archives
            .iter()
            .any(|known| known.root == root || known.archive_id == *archive_id)
    }

    pub(super) fn remember(&mut self, root: &str, archive_id: ArchiveId) -> bool {
        let entry = KnownArchive::new(root, archive_id);
        if self.archives.contains(&entry) {
            return false;
        }
        self.archives.push(entry);
        true
    }

    pub(super) fn replace_root(&mut self, root: &str, archive_id: Option<ArchiveId>) -> bool {
        let replacement: Vec<KnownArchive> = archive_id
            .map(|id| KnownArchive::new(root, id))
            .into_iter()
            .collect();
        if self.at_root(root).eq(replacement.iter()) {
            return false;
        }
        self.archives.retain(|known| known.root != root);
        self.archives.extend(replacement);
        true
    }

    pub(super) fn forget(&mut self, root: &str, archive_id: Option<&ArchiveId>) -> bool {
        let before = self.archives.len();
        self.archives
            .retain(|known| known.root != root && Some(&known.archive_id) != archive_id);
        self.archives.len() != before
    }

    fn at_root<'a>(&'a self, root: &'a str) -> impl Iterator<Item = &'a KnownArchive> {
        self.archives.iter().filter(move |known| known.root == root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> ArchiveId {
        ArchiveId::from_bytes([byte; 16])
    }

    fn registry_with(entries: &[(&str, u8)]) -> Registry {
        let mut registry = Registry::default();
        for (root, byte) in entries {
            registry.remember(root, id(*byte));
        }
        registry
    }

    #[test]
    fn a_matching_root_or_a_matching_id_pins() {
        let registry = registry_with(&[("/a", 1)]);
        assert!(registry.pins("/a", &id(9)));
        assert!(registry.pins("/elsewhere", &id(1)));
        assert!(!registry.pins("/elsewhere", &id(9)));
    }

    #[test]
    fn remember_is_idempotent() {
        let mut registry = registry_with(&[("/a", 1)]);
        assert!(!registry.remember("/a", id(1)));
        assert!(registry.remember("/a", id(2)));
    }

    #[test]
    fn replace_root_swaps_only_the_entries_of_that_root() {
        let mut registry = registry_with(&[("/a", 1), ("/b", 2)]);
        assert!(registry.replace_root("/a", Some(id(3))));
        assert_eq!(registry, registry_with(&[("/b", 2), ("/a", 3)]));
    }

    #[test]
    fn replace_root_with_the_same_entry_changes_nothing() {
        let mut registry = registry_with(&[("/a", 1)]);
        assert!(!registry.replace_root("/a", Some(id(1))));
    }

    #[test]
    fn replace_root_without_an_id_drops_the_root() {
        let mut registry = registry_with(&[("/a", 1), ("/b", 2)]);
        assert!(registry.replace_root("/a", None));
        assert!(!registry.replace_root("/a", None));
        assert_eq!(registry, registry_with(&[("/b", 2)]));
    }

    #[test]
    fn forget_removes_entries_matching_the_root_or_the_id() {
        let mut registry = registry_with(&[("/a", 1), ("/b", 2), ("/c", 1), ("/d", 4)]);
        assert!(registry.forget("/b", Some(&id(1))));
        assert_eq!(registry, registry_with(&[("/d", 4)]));
        assert!(!registry.forget("/zzz", None));
    }

    #[test]
    fn parse_round_trips_and_rejects_bad_input() {
        let registry = registry_with(&[("/a", 1)]);
        let json = registry.to_json().unwrap();
        assert_eq!(Registry::parse(&json), Ok(registry));
        assert_eq!(Registry::parse(b"not json"), Err(RecordFailure::Corrupt));
        assert_eq!(
            Registry::parse(br#"{"version":2,"archives":[]}"#),
            Err(RecordFailure::UnsupportedVersion)
        );
        assert_eq!(
            Registry::parse(br#"{"version":1,"archives":[],"extra":1}"#),
            Err(RecordFailure::Corrupt)
        );
    }
}
