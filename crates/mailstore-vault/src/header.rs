use serde::{Deserialize, Serialize};

use crate::archive_id::ArchiveId;
use crate::error::VaultError;
use crate::slot::{KeySlot, SlotKind};

pub const FORMAT_NAME: &str = "mailstore-vault";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultMode {
    Encrypted,
    Plaintext,
}

#[derive(Deserialize)]
struct FormatProbe {
    format: String,
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeaderDocument {
    format: String,
    version: u32,
    archive_id: ArchiveId,
    mode: VaultMode,
    slots: Vec<KeySlot>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultHeader {
    archive_id: ArchiveId,
    mode: VaultMode,
    slots: Vec<KeySlot>,
}

fn malformed(error: impl std::fmt::Display) -> VaultError {
    VaultError::MalformedHeader(error.to_string())
}

fn unserializable(error: impl std::fmt::Display) -> VaultError {
    VaultError::HeaderSerialization(error.to_string())
}

fn count_slots(slots: &[KeySlot], kind: SlotKind) -> usize {
    slots.iter().filter(|slot| slot.kind() == kind).count()
}

impl VaultHeader {
    pub fn from_json(bytes: &[u8]) -> Result<Self, VaultError> {
        let probe: FormatProbe = serde_json::from_slice(bytes).map_err(malformed)?;
        if probe.format != FORMAT_NAME {
            return Err(malformed("unknown format name"));
        }
        if probe.version != FORMAT_VERSION {
            return Err(VaultError::UnsupportedVersion(probe.version));
        }
        let document: HeaderDocument = serde_json::from_slice(bytes).map_err(malformed)?;
        let header = Self::new(document.archive_id, document.mode, document.slots);
        header.validate()?;
        Ok(header)
    }

    pub fn to_json(&self) -> Result<Vec<u8>, VaultError> {
        let document = HeaderDocument {
            format: FORMAT_NAME.to_owned(),
            version: FORMAT_VERSION,
            archive_id: self.archive_id,
            mode: self.mode,
            slots: self.slots.clone(),
        };
        let mut json = serde_json::to_vec_pretty(&document).map_err(unserializable)?;
        json.push(b'\n');
        Ok(json)
    }

    pub fn archive_id(&self) -> &ArchiveId {
        &self.archive_id
    }

    pub fn mode(&self) -> VaultMode {
        self.mode
    }

    pub(crate) fn new(archive_id: ArchiveId, mode: VaultMode, slots: Vec<KeySlot>) -> Self {
        Self {
            archive_id,
            mode,
            slots,
        }
    }

    pub(crate) fn password_slot(&self) -> Option<&KeySlot> {
        self.slot_of_kind(SlotKind::Password)
    }

    pub(crate) fn recovery_slot(&self) -> Option<&KeySlot> {
        self.slot_of_kind(SlotKind::Recovery)
    }

    pub(crate) fn replace_password_slot(&mut self, slot: KeySlot) {
        match self
            .slots
            .iter_mut()
            .find(|existing| existing.kind() == SlotKind::Password)
        {
            Some(existing) => *existing = slot,
            None => self.slots.push(slot),
        }
    }

    fn slot_of_kind(&self, kind: SlotKind) -> Option<&KeySlot> {
        self.slots.iter().find(|slot| slot.kind() == kind)
    }

    fn validate(&self) -> Result<(), VaultError> {
        match self.mode {
            VaultMode::Plaintext if !self.slots.is_empty() => {
                Err(malformed("plaintext vault must not have key slots"))
            }
            VaultMode::Encrypted => self.validate_encrypted_slots(),
            VaultMode::Plaintext => Ok(()),
        }
    }

    fn validate_encrypted_slots(&self) -> Result<(), VaultError> {
        if count_slots(&self.slots, SlotKind::Password) != 1 {
            return Err(malformed("encrypted vault needs exactly one password slot"));
        }
        if count_slots(&self.slots, SlotKind::Recovery) > 1 {
            return Err(malformed(
                "encrypted vault allows at most one recovery slot",
            ));
        }
        for slot in &self.slots {
            if let KeySlot::Password { argon2id, .. } = slot {
                argon2id.validate()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_failures_map_to_malformed_header() {
        assert!(matches!(
            malformed("bad"),
            VaultError::MalformedHeader(text) if text == "bad"
        ));
    }

    #[test]
    fn serialization_failures_map_to_their_own_variant() {
        assert!(matches!(
            unserializable("bad"),
            VaultError::HeaderSerialization(text) if text == "bad"
        ));
    }
}
