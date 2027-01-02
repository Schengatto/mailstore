use std::ops::{Deref, RangeInclusive};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mailstore_core::{
    ArchiveAccess, CatalogSink, Clock, IdleTimeout, KnownArchives, PreparedArchive, Protection,
    SinkArchive, TempAttachments, VaultSession,
};
use mailstore_imap::SyncReport;
use mailstore_imap_fake::FakeFolder;
use mailstore_store::{AccountId, DeviceId, LockOwner, SystemWallClock};
use mailstore_vault::RecoveryCode;
use tempfile::TempDir;

use super::{CountingAnalyzer, account_with, inbox_with_messages, run_sync, start_server};

pub const FOREIGN_DEVICE: &str = "0123456789abcdef0123456789abcdef";
pub const FOREIGN_TOKEN: &str = "fedcba9876543210fedcba9876543210";
pub const LONG_AGO_MS: u64 = 1_000;
pub const LOCK_LOST_DEADLINE: Duration = Duration::from_secs(90);
pub const POLL_STEP: Duration = Duration::from_millis(250);

pub fn write_foreign_lock(root: &Path, heartbeat_at_ms: u64) {
    let record = format!(
        "{{\"format\":\"mailstore-lock\",\"version\":1,\"device_id\":\"{FOREIGN_DEVICE}\",\
         \"pid\":4242,\"owner_token\":\"{FOREIGN_TOKEN}\",\"acquired_at_ms\":{LONG_AGO_MS},\
         \"heartbeat_at_ms\":{heartbeat_at_ms}}}\n"
    );
    std::fs::write(root.join(".lock"), record).unwrap();
}

pub fn now_ms() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(elapsed.as_millis()).unwrap()
}

#[derive(Clone)]
pub struct FakeClock {
    now: Arc<Mutex<Instant>>,
}

impl FakeClock {
    pub fn advance(&self, duration: Duration) {
        *self.now.lock().unwrap() += duration;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }
}

pub fn test_owner() -> LockOwner {
    LockOwner::new(DeviceId::generate().unwrap(), std::process::id())
}

pub struct ScratchKnownArchives {
    _directory: TempDir,
    known_archives: KnownArchives,
}

impl Deref for ScratchKnownArchives {
    type Target = KnownArchives;

    fn deref(&self) -> &KnownArchives {
        &self.known_archives
    }
}

pub fn scratch_known_archives() -> ScratchKnownArchives {
    let directory = TempDir::new().unwrap();
    let known_archives = KnownArchives::in_directory(directory.path());
    ScratchKnownArchives {
        _directory: directory,
        known_archives,
    }
}

pub fn create_archive(
    root: &Path,
    protection: Protection<'_>,
) -> (PreparedArchive, Option<RecoveryCode>) {
    PreparedArchive::create(root, test_owner(), protection, &scratch_known_archives()).unwrap()
}

pub fn fake_clock_session(scratch: &Path) -> (VaultSession<FakeClock>, FakeClock) {
    let clock = FakeClock {
        now: Arc::new(Mutex::new(Instant::now())),
    };
    let attachments = TempAttachments::new(scratch.join("attachments"));
    let session = VaultSession::new(clock.clone(), IdleTimeout::default(), attachments);
    (session, clock)
}

pub fn installed_session(
    root: &Path,
    scratch: &Path,
    protection: Protection<'_>,
) -> VaultSession<FakeClock> {
    let (prepared, _code) = create_archive(root, protection);
    let (mut session, _clock) = fake_clock_session(scratch);
    session.install(prepared);
    session
}

pub async fn sync_inbox(
    access: &ArchiveAccess<'_>,
    account: AccountId,
    uids: RangeInclusive<u32>,
) -> SyncReport {
    sync_folder(access, account, inbox_with_messages(7, uids)).await
}

pub async fn sync_folder(
    access: &ArchiveAccess<'_>,
    account: AccountId,
    folder: FakeFolder,
) -> SyncReport {
    let catalog = access.catalog().unwrap();
    let blobs = access.blobs();
    let analyzer = CountingAnalyzer::default();
    let clock = SystemWallClock;
    let archive = SinkArchive {
        catalog: &catalog,
        blobs: &blobs,
    };
    let mut sink = CatalogSink::new(archive, &analyzer, &clock, account);
    let server = start_server(account_with([folder])).await;
    run_sync(&server, &mut sink).await
}
