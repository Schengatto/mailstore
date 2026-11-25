use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::device_id::{DeviceId, decode_hex_id, random_bytes};
use super::holder::LockOwner;
use super::wall_clock::{from_epoch_ms, to_epoch_ms};
use crate::error::StoreError;

pub(crate) const LOCK_FORMAT: &str = "mailstore-lock";
pub(crate) const LOCK_VERSION: u32 = 1;
pub(crate) const MAX_LOCK_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnerToken([u8; 16]);

impl OwnerToken {
    pub(crate) fn generate() -> Result<Self, StoreError> {
        random_bytes().map(Self)
    }

    pub(crate) fn to_hex(self) -> String {
        base16ct::lower::encode_string(&self.0)
    }

    pub(crate) fn from_hex(hex: &str) -> Option<Self> {
        decode_hex_id(hex).map(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParsedRecord {
    pub(crate) device_id: DeviceId,
    pub(crate) pid: u32,
    pub(crate) owner_token: OwnerToken,
    pub(crate) acquired_at_ms: u64,
    pub(crate) heartbeat_at_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockRecord {
    format: String,
    version: u32,
    device_id: String,
    pid: u32,
    owner_token: String,
    acquired_at_ms: u64,
    heartbeat_at_ms: u64,
}

pub(crate) fn parse(bytes: &[u8]) -> Option<ParsedRecord> {
    if bytes.len() > MAX_LOCK_BYTES {
        return None;
    }
    let record: LockRecord = serde_json::from_slice(bytes).ok()?;
    if record.format != LOCK_FORMAT || record.version != LOCK_VERSION {
        return None;
    }
    from_epoch_ms(record.acquired_at_ms)?;
    from_epoch_ms(record.heartbeat_at_ms)?;
    Some(ParsedRecord {
        device_id: DeviceId::from_hex(&record.device_id)?,
        pid: record.pid,
        owner_token: OwnerToken::from_hex(&record.owner_token)?,
        acquired_at_ms: record.acquired_at_ms,
        heartbeat_at_ms: record.heartbeat_at_ms,
    })
}

pub(crate) fn serialize(parsed: &ParsedRecord) -> Vec<u8> {
    let record = LockRecord {
        format: LOCK_FORMAT.to_owned(),
        version: LOCK_VERSION,
        device_id: parsed.device_id.to_hex(),
        pid: parsed.pid,
        owner_token: parsed.owner_token.to_hex(),
        acquired_at_ms: parsed.acquired_at_ms,
        heartbeat_at_ms: parsed.heartbeat_at_ms,
    };
    let mut bytes = serde_json::to_vec_pretty(&record).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

pub(crate) fn render(
    owner: LockOwner,
    owner_token: OwnerToken,
    acquired_at: SystemTime,
    heartbeat_at: SystemTime,
) -> Vec<u8> {
    serialize(&ParsedRecord {
        device_id: owner.device_id(),
        pid: owner.pid(),
        owner_token,
        acquired_at_ms: to_epoch_ms(acquired_at),
        heartbeat_at_ms: to_epoch_ms(heartbeat_at),
    })
}

#[cfg(test)]
mod tests;
