use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::STALE_AFTER;
use super::device_id::DeviceId;
use super::record::{self, OwnerToken};
use super::wall_clock::from_epoch_ms;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockOwner {
    device_id: DeviceId,
    pid: u32,
}

impl LockOwner {
    pub fn current(device_id: DeviceId) -> Self {
        Self::new(device_id, std::process::id())
    }

    pub fn new(device_id: DeviceId, pid: u32) -> Self {
        Self { device_id, pid }
    }

    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockHolder {
    identity: Option<(DeviceId, u32)>,
    heartbeat_at: SystemTime,
    fingerprint: [u8; 32],
    token: Option<OwnerToken>,
}

impl LockHolder {
    pub(crate) fn from_file(bytes: &[u8], modified: SystemTime) -> Self {
        let fingerprint = Sha256::digest(bytes).into();
        match record::parse(bytes) {
            Some(parsed) => Self {
                identity: Some((parsed.device_id, parsed.pid)),
                heartbeat_at: from_epoch_ms(parsed.heartbeat_at_ms).unwrap_or(modified),
                fingerprint,
                token: Some(parsed.owner_token),
            },
            None => Self {
                identity: None,
                heartbeat_at: modified,
                fingerprint,
                token: None,
            },
        }
    }

    pub fn device_id(&self) -> Option<DeviceId> {
        self.identity.map(|(device_id, _)| device_id)
    }

    pub fn pid(&self) -> Option<u32> {
        self.identity.map(|(_, pid)| pid)
    }

    pub fn heartbeat_at(&self) -> SystemTime {
        self.heartbeat_at
    }

    pub fn is_readable(&self) -> bool {
        self.identity.is_some()
    }

    pub(crate) fn same_content(&self, other: &Self) -> bool {
        self.fingerprint == other.fingerprint
    }

    pub(crate) fn is_stale(&self, now: SystemTime) -> bool {
        now.duration_since(self.heartbeat_at)
            .is_ok_and(|age| age > STALE_AFTER)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::archive_lock::record::render;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn holder_with_heartbeat(heartbeat_seconds: u64) -> LockHolder {
        let owner = LockOwner::new(DeviceId::generate().unwrap(), 7);
        let token = OwnerToken::generate().unwrap();
        let bytes = render(owner, token, at(1), at(heartbeat_seconds));
        LockHolder::from_file(&bytes, at(0))
    }

    #[test]
    fn readable_holder_reports_identity_and_heartbeat() {
        let holder = holder_with_heartbeat(1_000);
        assert!(holder.is_readable());
        assert_eq!(holder.pid(), Some(7));
        assert_eq!(holder.heartbeat_at(), at(1_000));
    }

    #[test]
    fn unreadable_holder_uses_modification_time() {
        let holder = LockHolder::from_file(b"garbage", at(55));
        assert!(!holder.is_readable());
        assert_eq!(holder.device_id(), None);
        assert_eq!(holder.heartbeat_at(), at(55));
    }

    #[test]
    fn staleness_boundaries() {
        let holder = holder_with_heartbeat(1_000);
        assert!(!holder.is_stale(at(1_120)));
        assert!(holder.is_stale(at(1_121)));
        assert!(!holder.is_stale(at(900)));
    }

    #[test]
    fn fingerprint_changes_with_content() {
        let first = LockHolder::from_file(b"one", at(0));
        assert_eq!(first, LockHolder::from_file(b"one", at(0)));
        assert_ne!(first, LockHolder::from_file(b"two", at(0)));
    }
}
