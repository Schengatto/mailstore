# Sync engine

How one account is archived incrementally over IMAP. Implemented by `SyncEngine`
(`crates/mailstore-imap/src/sync/`) and `CatalogSink` (`crates/mailstore-core/src/catalog_sink/`).
Where this text and the code disagree, the code wins; report it. Paths are relative to `src/`.

`mailstore-imap` owns the algorithm and knows nothing about storage. It talks to an
`ArchiveSink` (`sink.rs:47`); `mailstore-core` implements it with `CatalogSink`, which writes
the blob store and the catalog. The engine uses one `ReadOnlySession`, so it sends only `LIST`,
`EXAMINE`, `UID SEARCH`, `UID FETCH` of `BODY.PEEK[]` and `LOGOUT` (`imap-session.md`).

`SyncEngine::new(SyncRequest, &mut sink, &observer, SyncCancel)`, then `run()`
(`engine.rs:26`, `engine.rs:41`). `run` returns a `SyncReport`; every ending is its `outcome`.

## Run

1. Emit `Connecting`, open the session (`engine.rs:42`, `engine.rs:75`).
2. `LIST`, keep selectable folders, emit `FoldersListed` (`engine.rs:80-91`). A `LIST` answered
   `NO` or `BAD`, or cut off before its tagged reply, ends the run before any folder: no folder
   cursor is read and `last_sync_at` is not stamped.
3. For each folder in listed order, check cancel, then `sync_folder` (`engine.rs:92-104`).
4. After the last folder, `sink.mark_account_synced()` (`engine.rs:105`). A folder that failed
   alone does not stop the run or this call.
5. `LOGOUT` when the session is still usable and no command was dropped (`engine.rs:64-71`,
   `halt.rs:22-30`), then emit `Finished(report)` (`engine.rs:44`).

## Folder

`sync_folder` (`folder.rs:25`):

1. `sink.folder_cursor(folder)` gives the stored `FolderCursor`. Then `EXAMINE`.
2. `plan_uids` (`uids.rs:15`). The resume point is the stored `uid_next` (at least 1) when the
   stored UIDVALIDITY equals the server one, else 1 (`uids.rs:39-45`). A changed UIDVALIDITY is
   a full re-walk.
3. With a server `UIDNEXT`, `UID SEARCH` runs in chunks of `SEARCH_CHUNK` = 5000 UIDs up to
   `UIDNEXT - 1`. Without `UIDNEXT` (`Fault::OmitUidNext` in tests), one open
   `UID SEARCH low:*` runs. When `EXAMINE` reported `EXISTS` 0 and a `UIDNEXT`, the final mark
   is `max(low, UIDNEXT)`, so an empty folder is not searched again next run. Otherwise the
   final mark is the last UID found plus 1, or `low` when none is found (`uids.rs:21-44`,
   `mod.rs:21`). Mail that arrives above the last found UID during the run is picked up by the
   next run.
4. Emit `FolderStarted`. Fetch each UID, call `sink.archive_message`, emit `MessageProgress`
   (`folder.rs:75-122`).
5. `sink.complete_folder` with the watermark cursor, then `FolderFinished` (`folder.rs:149`).
   A non-empty folder with no new UIDs keeps its mark at `low`.

A `UID SEARCH` answered `NO` fails the folder with `Rejected`; one answered `BAD` or cut off
before its tagged reply ends the run. In both cases the folder's mark does not move.

## Watermark

The cursor given to the sink starts at `uid_next = low` with the server UIDVALIDITY
(`folder.rs:44-53`). `Watermark` (`watermark.rs`) moves it:

- A processed UID (archived, known or tombstoned) sets `uid_next = uid + 1`
  (`watermark.rs:35-39`). A tombstoned message therefore never holds the watermark.
- A skipped UID calls `hold_at(uid)`. The watermark then never goes above the lowest held UID,
  even when later UIDs are archived, and the final mark is capped the same way
  (`watermark.rs:19-29`, `watermark.rs:53-56`). The next run starts at the held UID and
  fetches it and every later UID again; the digest is known and the placement is updated.

## Batches and consistency

- The engine calls `sink.commit_batch(cursor)` every `COMMIT_EVERY` = 50 processed UIDs
  (skipped ones count), and once more when the walk stops early with unsaved work. On a normal
  end, `complete_folder` commits the tail (`watermark.rs:41-47`, `folder.rs:59-73`,
  `folder.rs:88-90`, `mod.rs:22`).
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
- The engine also checks the token before each folder (`engine.rs:93`). A sink call is never
  interrupted.
- A cancel requested before `run` stops at the first command: outcome `Cancelled`, no folder
  cursor read, no archive write (`engine.rs:75-78`, `halt.rs:43-51`).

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

A `SinkError` ends the run with `FailureCode::Archive`. Every sink call goes through
`sink_result` (`engine.rs:52-57`), which also keeps the error's `Display` text in
`SyncReport.archive_error`. That text names the storage failure and holds no message bytes or
credentials. A failed folder is
listed in `SyncReport.folders_failed` and the run continues. A skipped message is listed in
`SyncReport.skipped_messages` and holds the watermark.

Known gap (follow-up MAIL-62): `async-imap` 0.12 ignores the tagged status of `UID FETCH`, so
a server `NO` there surfaces as `MissingBody`, not `Rejected`. `SkipReason::Rejected` is
unreachable today; the message is still skipped and holds the watermark.

## Events and report

`SyncObserver::on_event(&self, SyncEvent)` is called inline from the run (`events.rs:96`).
Events: `Connecting`, `FoldersListed`, `FolderStarted`, `MessageProgress`, `FolderFinished`,
`Finished` (`events.rs:72-93`). Events and errors carry folder paths and counts only: no
credentials, no message bytes.

A folder whose `EXAMINE` or `UID SEARCH` fails gets `FolderFinished { Failed }` with no
`FolderStarted` before it (`folder.rs:124-133`). Do not expect the two events in pairs.
`MessageProgress` counts processed UIDs, committed or not.

`SyncReport` (`events.rs:54-62`) holds `outcome`, `messages_added` (new message rows),
`placements_added` (new placements), `folders_completed`, `folders_failed`,
`skipped_messages` and `archive_error`. A known message adds a placement but no message
(`events.rs:65-68`). The two counts include only work whose batch was committed: results wait
in the folder walk and are folded into the report by `commit_batch` and `complete_folder`
(`folder.rs:135-147`). After `Failed(Archive)` they leave out the rolled-back batch.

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

1. `folder_cursor` drops any open batch (rollback), then `Catalog::folder_record`
   (`mod.rs:80-94`).
2. `archive_message` begins a batch if none is open (`mod.rs:54-59`, `mod.rs:96-117`), then:
   1. `BlobStore::put` with `batch.tombstones()`. A tombstoned digest returns `Tombstoned` and
      `Skipped` with no row (`archiver.rs:41-49`).
   2. Look up the message row by digest. When it exists, the analyzer is not called
      (`archiver.rs:71-73`). Otherwise `MessageAnalyzer::analyze`, then `record_message`
      (`archiver.rs:74-86`).
   3. `record_placement` (`archiver.rs:51-62`).
   A failure drops the batch, which rolls it back.
3. `commit_batch` runs `CatalogBatch::commit` with the cursor as `FolderMark`
   (`mod.rs:119-125`).
4. `complete_folder` runs `CatalogBatch::complete`, which also removes old-UIDVALIDITY
   placements replaced by a new-UIDVALIDITY one (`mod.rs:127-133`).
5. `mark_account_synced` sets `accounts.last_sync_at`, outside any batch (`mod.rs:135-140`).

`MessageAnalyzer` has no production implementation yet: the MIME parser arrives with MAIL-38
and MAIL-41. Tests use a stub that reads the `Subject:` header.
