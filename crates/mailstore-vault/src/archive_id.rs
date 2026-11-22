use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::VaultError;
use crate::random::random_bytes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveId([u8; 16]);

impl ArchiveId {
    pub fn generate() -> Result<Self, VaultError> {
        random_bytes().map(Self)
    }

    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        base16ct::lower::encode_string(&self.0)
    }

    pub fn from_hex(hex: &str) -> Result<Self, VaultError> {
        let malformed = || VaultError::MalformedHeader("invalid archive id".to_owned());
        let decoded = base16ct::mixed::decode_vec(hex).map_err(|_| malformed())?;
        let bytes = <[u8; 16]>::try_from(decoded).map_err(|_| malformed())?;
        Ok(Self(bytes))
    }
}

impl Serialize for ArchiveId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for ArchiveId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        Self::from_hex(&hex).map_err(serde::de::Error::custom)
    }
}
