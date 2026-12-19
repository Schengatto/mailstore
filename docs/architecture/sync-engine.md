# Sync engine

How one account is archived incrementally over IMAP. Implemented by `SyncEngine`
(`crates/mailstore-imap/src/sync/`) and `CatalogSink` (`crates/mailstore-core/src/catalog_sink/`).
Where this text and the code disagree, the code wins; report it. Paths are relative to `src/`.

`mailstore-imap` owns the algorithm and knows nothing about storage. It talks to an
`ArchiveSink` (`sink.rs:47`); `mailstore-core` implements it with `CatalogSink`, which writes
the blob store and the catalog. The engine uses one `ReadOnlySession`, so it sends only `LIST`,
`EXAMINE`, `UID SEARCH`, `UID FETCH` of `BODY.PEEK[]` and `LOGOUT` (`imap-session.md`).

`SyncEngine::new(SyncRequest, &mut sink, &observer, SyncCancel)`, then `run()`
(`engine.rs:31`, `engine.rs:52`). `run` returns a `SyncReport`; every ending is its `outcome`.

## Run

1. Emit `Connecting`, open the session (`engine.rs:53`, `engine.rs:86`).
2. `LIST`, keep selectable folders, emit `FoldersListed` (`engine.rs:91-102`). A `LIST` answered
   `NO` or `BAD`, or cut off before its tagged reply, ends the run before any folder: no folder
   cursor is read and `last_sync_at` is not stamped.
3. For each folder in listed order, check cancel, then `sync_folder` (`engine.rs:103-115`).
4. After the last folder, `sink.mark_account_synced()` (`engine.rs:116`). A folder that failed
   alone does not stop the run or this call.
5. `LOGOUT` when the session is still usable and no command was dropped (`engine.rs:75-82`,
   `halt.rs:22-30`), then emit `Finished(report)` (`engine.rs:55`).

## Folder

`sync_folder` (`folder/mod.rs:46`):

1. `sink.folder_cursor(folder)` gives the stored `FolderCursor`. Then `EXAMINE`.
2. The resume point `low` is the stored `uid_next` (at least 1) when the stored UIDVALIDITY
   equals the server one, else 1 (`uids.rs:65-71`). A changed UIDVALIDITY is a full re-walk.
3. `plan_uids` (`uids.rs:27`) plans one window of at most `UID_WINDOW` = 10,000 UIDs from `low`
   (`mod.rs:23`). With a server `UIDNEXT`, `UID SEARCH` runs in chunks up to `UIDNEXT - 1` and
   stops once the window is full. A chunk is `SEARCH_CHUNK` = 5000 UIDs wide, or wider when the
   span needs more than `MAX_SEARCHES_PER_WINDOW` = 200 chunks, so one window never sends more
   than 200 searches (`uids.rs:73-105`). A `UIDNEXT` of 4294967295 costs 200 searches, not
   ~859,000. Without `UIDNEXT` (`Fault::OmitUidNext` in tests), one open `UID SEARCH low:*`
   runs. Each search keeps only the lowest UIDs it needs (`search_lowest_uids`), so a window
   holds at most `UID_WINDOW + 1` UIDs; the extra one shows that the window is full.
4. Emit `FolderStarted` with the size of the first window. Fetch each UID, call
   `sink.archive_message`, emit `MessageProgress` (`folder/mod.rs:111-131`). `done` and `total`
   count across windows; `total` grows when a new window starts.
5. When the window was full, commit the open batch, then plan the next window from the last
   UID of this window plus 1 and repeat step 4, in the same run (`folder/mod.rs:75-93`).
6. After the last window, the final mark: when `EXAMINE` reported `EXISTS` 0 and a `UIDNEXT`,
   it is `max(low, UIDNEXT)`, so an empty folder is not searched again next run. Otherwise it is
   the last UID found plus 1, or the window's `low` when none is found (`uids.rs:52-63`). Mail
   that arrives above the last found UID during the run is picked up by the next run.
7. `sink.complete_folder` with the watermark cursor, then `FolderFinished`. A non-empty folder
   with no new UIDs keeps its mark at `low`.

A `UID SEARCH` answered `NO` fails the folder with `Rejected`; one answered `BAD` or cut off
before its tagged reply ends the run. In both cases the folder's mark does not move.

## Watermark

The cursor given to the sink starts at `uid_next = low` with the server UIDVALIDITY
(`folder/mod.rs:28-42`). `Watermark` (`watermark.rs`) moves it:

- A processed UID (archived, known or tombstoned) sets `uid_next = uid + 1`
  (`watermark.rs:35-39`). A tombstoned message therefore never holds the watermark.
- A skipped UID calls `hold_at(uid)`. The watermark then never goes above the lowest held UID,
  even when later UIDs are archived, and the final mark is capped the same way
  (`watermark.rs:19-29`, `watermark.rs:53-56`). The next run starts at the held UID and
  fetches it and every later UID again; the digest is known and the placement is updated.

## Batches and consistency

- The engine calls `sink.commit_batch(cursor)` every `COMMIT_EVERY` = 50 processed UIDs
  (skipped ones count), once more when a full UID window ends, and once more when the walk
  stops early with unsaved work. On a normal end, `complete_folder` commits the tail
  (`watermark.rs:41-47`, `folder/mod.rs:75-109`, `folder/mod.rs:125-127`, `mod.rs:22`).
- Rows and the cursor of one batch become visible together or not at all
  (`CatalogBatch::commit`, `crates/mailstore-store/src/catalog/writes/batch.rs:120`), so the
  stored cursor never passes a UID whose row is not stored.
- A stop caused by a sink failure does not commit: the open batch is rolled back and the stored
  cursor stays at the last commit (`halt.rs:18-20`). Every other stop (cancel, timeout,
  connection loss) commits the unsaved work first.
- A zero-byte message is archived like any other: one row, length 0, one placement.

## Cancel

`SyncCancel` (`cancel.rs:13`) is a cloneable token; `cancel()` works from any task.

- Every IMAP command runs through `guard_imap` (`cancel.rs:39-54`). If the token is already
  cancelled, no command is sent. Otherwise the command races the token, cancel wins, and the
  command future is dropped. That marks the session unusable: no `LOGOUT` is sent.
- The engine also checks the token before each folder (`engine.rs:104`). A sink call is never
  interrupted.
- A cancel requested before `run` stops at the first command: outcome `Cancelled`, no folder
  cursor read, no archive write (`engine.rs:86-89`, `halt.rs:43-51`).

## Errors

`classify` (`classify.rs:18-45`) maps each `ImapError` by its stage (`Session`: open and
`LIST`; `Folder`: `EXAMINE` and `UID SEARCH`; `Fetch`: `UID FETCH`) to one of: end the run,
fail one folder, skip one message. Stage dependent:

- `Rejected` (a tagged `NO`): `Session` (`LIST` included) ends the run with `Protocol`;
  `Folder` (`EXAMINE` or `UID SEARCH`) fails the folder with `Rejected` and leaves its mark
  where it was; `Fetch` skips the message with `Rejected`.
- `MissingBody`: `Fetch` skips the message with `MissingBody`; elsewhere the run ends with
  `Internal`.
- `MissingUidValidity`: `Folder` fails the folder with `MissingUidValidity`; elsewhere the run
  ends with `Internal`.

At every stage the run ends with: `Timeout` for `Timeout`; `Connection` for `ConnectionClosed`,
`Transport` and `Connect`; `Tls` for `Tls`, `StartTlsRejected`, `TlsConfiguration` and
`InvalidServerName`; `Authentication` for `AuthenticationFailed`; `Protocol` for `Protocol`;
`Internal` for `InvalidUidRange`.

A `ConnectionClosed` during `EXAMINE` or `UID SEARCH` (for example `* BYE` and a clean close
before the tagged reply) ends the run with `Connection`; it never fails only that folder.

A `LIST`, `EXAMINE`, `UID SEARCH` or `UID FETCH` whose untagged lines pass `MAX_REPLY_BYTES`
(16 MiB) fails with `Protocol` and ends the run with `Protocol`: the rest of that reply is never
read, so the session cannot serve another command (see `imap-session.md`, "Reply limit"). The
body of the requested message does not count toward the limit of its `UID FETCH`.

A `SinkError` ends the run with `FailureCode::Archive`. Every sink call goes through
`sink_result` (`engine.rs:63-68`), which also keeps the error's `Display` text in
`SyncReport.archive_error`. That text names the storage failure and holds no message bytes or
credentials. A failed folder is
listed in `SyncReport.folders_failed` and the run continues. A skipped message is listed in
`SyncReport.skipped_messages` (or counted in `skipped_messages_unlisted` past the cap) and
holds the watermark. A server `NO` on `UID FETCH` skips with `SkipReason::Rejected`; an `OK`
without a body for the requested UID skips with `SkipReason::MissingBody`.

## Events and report

`SyncObserver::on_event(&self, SyncEvent)` is called inline from the run (`events.rs:116`).
Events: `Connecting`, `FoldersListed`, `FolderStarted`, `MessageProgress`, `BatchCommitted`,
`MessageSkipped`, `FolderFinished`, `Finished` (`events.rs:82-113`). Events and errors carry
folder paths, UIDs and counts only: no credentials, no message bytes.

`BatchCommitted { path, messages }` is emitted from `count_committed` after every commit that
folded at least one archived message into the report: each batch commit and the final commit in
`complete_folder`. The `messages` values of one run add up to the committed message count of
the report. `MessageSkipped { path, uid, reason }` is emitted for every skip, right after the
report records it, including the skips past `MAX_LISTED_SKIPPED_MESSAGES` that the report only
counts.

A folder whose `EXAMINE` or first-window `UID SEARCH` fails gets `FolderFinished { Failed }`
with no `FolderStarted` before it (`engine.rs:120-129`). A search that fails in a later window
comes after `FolderStarted`. Do not expect the two events in pairs.
`MessageProgress` counts processed UIDs, committed or not.

`SyncReport` (`events.rs:55-64`) holds `outcome`, `messages_added` (new message rows),
`placements_added` (new placements), `folders_completed`, `folders_failed`,
`skipped_messages`, `skipped_messages_unlisted` and `archive_error`. A known message adds a
placement but no message (`events.rs:67-70`). `skipped_messages` lists at most
`MAX_LISTED_SKIPPED_MESSAGES` = 1000 skips (`mod.rs:25`); every later skip only adds 1 to
`skipped_messages_unlisted` (`events.rs:72-78`), so a server that fails every fetch cannot grow
the report without bound. The two counts include only work whose batch was committed: results wait
in the folder walk and are folded into the report by `commit_batch` and `complete_folder`
(`folder/commit.rs:8-39`). After `Failed(Archive)` they leave out the rolled-back batch.

## `ArchiveSink` contract

- `folder_cursor(folder)`: return the stored cursor; a new folder starts at UIDVALIDITY 0 and
  `uid_next` 1. Called once per folder, before `EXAMINE`.
- `archive_message(cursor, message)`: store the message and its placement, return `Archived`
  (message `Added`, `Known` or `Tombstoned`; placement `Added`, `Updated` or `Skipped`). It
  must be idempotent per digest, folder and UID. A tombstoned digest gets no placement.
- `commit_batch(cursor)`: persist everything since the last commit together with `cursor`.
- `complete_folder(cursor)`: persist the final cursor; may drop stale placements.
- `mark_account_synced()`: record the end of a walk over every folder.

## `CatalogSink` order of writes

`crates/mailstore-core/src/catalog_sink/mod.rs`, `archiver.rs`:

The sink holds no transaction between calls. `archive_message` reads the catalog with plain
reads and queues its writes in `PendingWrites` (`pending.rs`). `commit_batch` and
`complete_folder` open one `IMMEDIATE` batch, write the queue and the watermark, and commit,
so the write lock lasts milliseconds and another account's sync or a UI write is not blocked
for network time.

1. `folder_cursor` clears the queue, then `Catalog::folder_record`.
2. `archive_message`, with no transaction:
   1. `BlobStore::put` with `Catalog::tombstones()`. A tombstoned digest returns `Tombstoned`
      and `Skipped`, and queues nothing.
   2. Decide `Added` or `Known` from the queue first (a digest queued earlier in this folder
      is `Known`), then from `Catalog::message_row_id`. When the message is known, the analyzer
      is not called. Otherwise `MessageAnalyzer::analyze` and the message is queued.
   3. Decide `Added` or `Updated` for the placement with `Catalog::placement_exists` and queue
      the placement. A message queued in this folder has no stored placement, so it is `Added`.
   4. A cursor that does not match the open folder fails the call and clears the queue.
3. `commit_batch` begins the batch, writes the queued messages and then the placements, and
   runs `CatalogBatch::commit` with the cursor as `FolderMark`. An empty queue still writes
   the watermark. Inside the `IMMEDIATE` transaction every queued message and placement is
   checked with `CatalogBatch::tombstones()` first: a digest tombstoned after the plain
   reads gets no row and no placement, and the watermark still advances. A placement whose
   message row is missing and whose digest is not tombstoned fails with `MissingMessage`.
4. `complete_folder` does the same with `CatalogBatch::complete`, which also removes
   old-UIDVALIDITY placements replaced by a new-UIDVALIDITY one.
5. `mark_account_synced` sets `accounts.last_sync_at`, outside any batch.

The outcome is decided by a read before the commit. If two accounts archive the same new digest
at the same moment, both may count it as `Added`. Only the report counters are affected:
`record_message` finds the row by digest, so the catalog holds one row. The same applies to a
digest tombstoned between the read and the commit: the sink may report it `Added` or `Known`
while the flush skips it, so the counters can be stale, but the catalog never holds a row or
placement for a tombstoned digest written by the sink.

The production `MessageAnalyzer` is `mailstore_core::MimeAnalyzer` (see `parse.md`). The
sync tests run on it, wrapped in a counter that checks it runs once per new digest.

## Running a sync from the app

`crates/mailstore-core/src/sync/`: `prepare.rs`, `job.rs`, `credentials.rs`, `summary.rs`.

1. `prepare_sync(&mut session, account)` reads the account record and its stored password,
   then calls `begin_sync`, which registers a `SyncLease` for the account. It returns
   `PreparedSync { lease, account }`. A second sync of the same account is refused while the
   lease is held.
2. The caller builds `SyncJob { lease, account, session }`, where `session` is the shared
   `Arc<Mutex<VaultSession>>`, and calls `run_sync(job, SyncContext { remote, providers },
   &observer)`. `RemoteServices` holds the OAuth client registry, `AccessTokens` and the IMAP
   `TlsTrust`; `RemoteServices::production()` builds them with the web PKI roots.
3. Credentials: a stored password gives `Credentials::Password`. Otherwise the provider's OAuth
   client is resolved and `AccessTokens::access_token` returns a fresh token, refreshing it when
   it is near expiry; no stored token gives `ReauthorizationRequired`.
4. `SyncLease::open_store` opens a catalog connection and a blob store keyed by the lease, not by
   the session, so the session mutex is not held during network time. The engine writes through
   `LeasedSink(CatalogSink)`: every sink call first enters the lease gate and fails with
   `VaultLocked` once the lease is revoked.
5. The observer is wrapped in `ActivityObserver(ThrottledObserver(..))`: progress events are
   thinned to one per 100 ms, `Finished` is dropped, and the session's idle timer is refreshed at
   most every 30 s with a `try_lock` that never blocks.
6. `end_sync` releases the lease before `run_sync` returns, whatever the outcome.

### Lease and lock

Locking the vault revokes every lease and cancels its `SyncCancel`. The next sink call is
refused, so nothing is written after the lock returns; batches committed before it stay.

### Outcome

`SyncSummary { outcome, report }`, with `SyncRunOutcome`:

- `Completed`.
- `Cancelled(User)`: the run was cancelled by `cancel_sync`.
- `Cancelled(VaultLocked)`: the lease was revoked during the run, or the vault was locked before
  it started (credential lookup or `open_store` failed with `VaultLocked`).
- `Failed(error)`: an engine `FailureCode` other than `Archive` maps to
  `CoreError::Imap(ImapFailure)`; an `Archive` failure reports the error the sink kept; an error
  before the run (unknown provider, `ReauthorizationRequired`, token endpoint) is reported as is.

### Threading model

The future returned by `run_sync` is not `Send`: the observers keep their state in `Cell`s. It
must not be given to `tokio::spawn`. The app runs each sync on its own blocking thread with
`tauri::async_runtime::spawn_blocking(move || tauri::async_runtime::block_on(run_sync(..)))`, so
the future is driven on that thread while the IMAP I/O still runs on the shared Tauri tokio
runtime. If the blocking task panics, the app ends the lease itself, because `run_sync` never
reached its own `end_sync`, and reports an internal failure. Two accounts sync in parallel on two
such threads; each holds its own catalog connection, and `CatalogSink` keeps its write
transactions short (see above).
