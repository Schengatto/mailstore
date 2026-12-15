#![allow(dead_code)]

use std::fs;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mailstore_core::{
    CatalogSink, IdleTimeout, Protection, SharedSession, SinkArchive, SystemClock, TempAttachments,
    UnlockedVault, VaultSession,
};
use mailstore_imap::{
    ArchiveSink, ConnectionSettings, Credentials, ServerEndpoint, SyncCancel, SyncEngine,
    SyncEvent, SyncObserver, SyncReport, SyncRequest, Timeouts, TlsMode, TlsTrust,
};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, ListenMode};
use mailstore_store::{
    AccountId, BlobSealing, BlobStore, Catalog, MemoryTombstones, MessageAnalyzer, MessageDigest,
    MessageMetadata, MessageRef, MessageText, NewAccount, SystemWallClock, WallClock,
};
use mailstore_vault::{Argon2idParams, Credential, create_encrypted_vault, create_plaintext_vault};
use rusqlite::{Connection, OpenFlags};
use secrecy::SecretString;

pub mod archive;
pub mod catalog_seed;

pub const USERNAME: &str = "archiver";
pub const PASSWORD: &str = "secret";

pub const TEST_PARAMS: Argon2idParams = Argon2idParams {
    memory_kib: 19_456,
    iterations: 1,
    parallelism: 1,
};

pub fn plaintext_session(scratch: &Path) -> VaultSession<SystemClock> {
    let mut session = new_session(scratch);
    session
        .unlock_plaintext(&create_plaintext_vault().unwrap())
        .unwrap();
    session
}

pub fn encrypted_session(scratch: &Path) -> VaultSession<SystemClock> {
    let password = SecretString::from("correct horse");
    let created = create_encrypted_vault(&password, TEST_PARAMS).unwrap();
    let mut session = new_session(scratch);
    session
        .unlock_encrypted(&created.header, Credential::Password(&password))
        .unwrap();
    session
}

pub fn encrypted_archive_with_account(
    root: &Path,
    scratch: &Path,
) -> (SharedSession<archive::FakeClock>, AccountId) {
    let password = SecretString::from("correct horse");
    let protection = Protection::Password(&password, TEST_PARAMS);
    let mut session = archive::installed_session(root, scratch, protection);
    let account = {
        let access = session.archive().unwrap();
        access
            .catalog()
            .unwrap()
            .add_account(&oauth_account())
            .unwrap()
    };
    (Arc::new(Mutex::new(session)), account)
}

fn oauth_account() -> NewAccount<'static> {
    NewAccount {
        provider_id: "fake",
        display_name: "Archiver",
        kind: "imap",
        host: "127.0.0.1",
        port: 993,
        use_tls: true,
        username: USERNAME,
    }
}

#[derive(Clone)]
pub struct ManualWallClock {
    now: Arc<Mutex<SystemTime>>,
}

impl ManualWallClock {
    pub fn starting() -> Self {
        let start = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        Self {
            now: Arc::new(Mutex::new(start)),
        }
    }

    pub fn advance(&self, by: Duration) {
        *self.now.lock().unwrap() += by;
    }
}

impl WallClock for ManualWallClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }
}

fn new_session(scratch: &Path) -> VaultSession<SystemClock> {
    let attachments = TempAttachments::new(scratch.join("attachments"));
    VaultSession::new(SystemClock, IdleTimeout::default(), attachments)
}

#[derive(Default)]
pub struct StubAnalyzer {
    calls: AtomicUsize,
}

impl StubAnalyzer {
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl MessageAnalyzer for StubAnalyzer {
    fn analyze(&self, raw: &[u8]) -> (MessageMetadata, MessageText) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let content = String::from_utf8_lossy(raw);
        let subject = content
            .lines()
            .find_map(|line| line.strip_prefix("Subject: "))
            .unwrap_or_default()
            .to_owned();
        let text = MessageText {
            subject,
            ..MessageText::default()
        };
        (MessageMetadata::default(), text)
    }
}

pub struct Archive<'vault> {
    pub root: PathBuf,
    pub catalog: Catalog<'vault>,
    pub blobs: BlobStore<'vault>,
    pub account: AccountId,
    pub analyzer: StubAnalyzer,
    pub clock: SystemWallClock,
}

impl<'vault> Archive<'vault> {
    pub fn create(root: &Path, vault: &'vault UnlockedVault) -> Self {
        let catalog = Catalog::create(root, vault.catalog_key()).unwrap();
        let account = catalog
            .add_account(&NewAccount {
                provider_id: "generic",
                display_name: "Archiver",
                kind: "imap",
                host: "127.0.0.1",
                port: 993,
                use_tls: true,
                username: USERNAME,
            })
            .unwrap();
        Self {
            root: root.to_path_buf(),
            catalog,
            blobs: BlobStore::new(root, vault.blob_sealing()),
            account,
            analyzer: StubAnalyzer::default(),
            clock: SystemWallClock,
        }
    }

    pub fn sink(&self) -> CatalogSink<'_, 'vault, StubAnalyzer, SystemWallClock> {
        let archive = SinkArchive {
            catalog: &self.catalog,
            blobs: &self.blobs,
        };
        CatalogSink::new(archive, &self.analyzer, &self.clock, self.account)
    }

    pub fn blob_count(&self) -> usize {
        files_under(&self.root.join("blobs")).len()
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.read_only_connection()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }

    pub fn folder_mark(&self, path: &str) -> (i64, i64) {
        self.read_only_connection()
            .query_row(
                "SELECT uid_validity, uid_next FROM folders WHERE path = ?1",
                [path],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    pub fn folder_paths(&self) -> Vec<String> {
        let connection = self.read_only_connection();
        let mut statement = connection
            .prepare("SELECT path FROM folders ORDER BY path")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    pub fn message_refs(&self) -> Vec<MessageRef> {
        let connection = self.read_only_connection();
        let mut statement = connection
            .prepare("SELECT digest, length FROM messages ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| {
                let digest: Vec<u8> = row.get(0)?;
                let length: i64 = row.get(1)?;
                Ok((digest, length))
            })
            .unwrap()
            .map(|row| {
                let (digest, length) = row.unwrap();
                MessageRef {
                    digest: MessageDigest::from_bytes(digest.try_into().unwrap()),
                    length: u64::try_from(length).unwrap(),
                }
            })
            .collect()
    }

    fn read_only_connection(&self) -> Connection {
        Connection::open_with_flags(
            self.root.join("catalog.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap()
    }
}

pub fn files_under(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| {
            if path.is_dir() {
                files_under(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

pub fn digest_of(raw: &[u8]) -> MessageDigest {
    let scratch = tempfile::tempdir().unwrap();
    let store = BlobStore::new(scratch.path(), BlobSealing::Plaintext);
    *store
        .put(raw, &MemoryTombstones::default())
        .unwrap()
        .digest()
}

pub fn numbered_message(number: u32) -> Vec<u8> {
    format!("Subject: message {number}\r\n\r\nbody {number}\r\n").into_bytes()
}

pub fn inbox_with_messages(uid_validity: u32, uids: impl IntoIterator<Item = u32>) -> FakeFolder {
    uids.into_iter()
        .fold(FakeFolder::new("INBOX", uid_validity), |folder, uid| {
            folder.with_message(uid, &numbered_message(uid))
        })
}

pub fn account_with(folders: impl IntoIterator<Item = FakeFolder>) -> FakeAccount {
    folders.into_iter().fold(
        FakeAccount::new(USERNAME, PASSWORD),
        FakeAccount::with_folder,
    )
}

pub async fn start_server(account: FakeAccount) -> FakeImapServer {
    FakeImapServer::start(FakeScript::new(ListenMode::ImplicitTls, account))
        .await
        .expect("fake server starts")
}

#[derive(Default)]
pub struct ProgressObserver {
    pub cancel_at: Option<(usize, SyncCancel)>,
}

impl SyncObserver for ProgressObserver {
    fn on_event(&self, event: SyncEvent) {
        if let SyncEvent::MessageProgress { done, .. } = event
            && let Some((at, cancel)) = &self.cancel_at
            && done == *at
        {
            cancel.cancel();
        }
    }
}

pub async fn run_sync(server: &FakeImapServer, sink: &mut impl ArchiveSink) -> SyncReport {
    run(
        server,
        sink,
        ProgressObserver::default(),
        SyncCancel::default(),
    )
    .await
}

pub async fn run_cancelling_at(
    server: &FakeImapServer,
    sink: &mut impl ArchiveSink,
    done: usize,
) -> SyncReport {
    let cancel = SyncCancel::default();
    let observer = ProgressObserver {
        cancel_at: Some((done, cancel.clone())),
    };
    run(server, sink, observer, cancel).await
}

async fn run(
    server: &FakeImapServer,
    sink: &mut impl ArchiveSink,
    observer: ProgressObserver,
    cancel: SyncCancel,
) -> SyncReport {
    let settings = settings_for(server);
    let credentials = Credentials::Password {
        username: USERNAME.to_owned(),
        password: SecretString::from(PASSWORD.to_owned()),
    };
    let request = SyncRequest {
        settings: &settings,
        credentials: &credentials,
    };
    SyncEngine::new(request, sink, &observer, cancel)
        .run()
        .await
}

fn settings_for(server: &FakeImapServer) -> ConnectionSettings {
    let port = NonZeroU16::new(server.address().port()).expect("bound port is not zero");
    ConnectionSettings {
        endpoint: ServerEndpoint {
            host: "127.0.0.1".to_owned(),
            port,
            tls_mode: TlsMode::Tls,
        },
        trust: TlsTrust::with_root_certificates(vec![server.ca_certificate()])
            .expect("test trust builds"),
        timeouts: Timeouts::default(),
    }
}

pub fn files_contain(directory: &Path, needle: &[u8]) -> bool {
    files_under(directory).iter().any(|path| {
        fs::read(path)
            .unwrap()
            .windows(needle.len())
            .any(|window| window == needle)
    })
}
