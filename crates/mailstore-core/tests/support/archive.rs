use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mailstore_core::{
    ArchiveAccess, CatalogSink, Clock, IdleTimeout, PreparedArchive, Protection, SinkArchive,
    TempAttachments, VaultSession,
};
use mailstore_imap::SyncReport;
use mailstore_imap_fake::FakeFolder;
use mailstore_store::{AccountId, DeviceId, LockOwner, SystemWallClock};
use mailstore_vault::RecoveryCode;

use super::{CountingAnalyzer, account_with, inbox_with_messages, run_sync, start_server};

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

pub fn create_archive(
    root: &Path,
    protection: Protection<'_>,
) -> (PreparedArchive, Option<RecoveryCode>) {
    PreparedArchive::create(root, test_owner(), protection).unwrap()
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
