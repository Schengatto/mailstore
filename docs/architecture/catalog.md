# Catalog

The catalog is the archive's index: accounts, folders, message metadata, placements,
tombstones, credentials and the full-text index. It is one SQLite file, encrypted with
SQLCipher when the vault is encrypted. It lives in `mailstore-store`, module `catalog`.
Message bytes stay in the blob store; the catalog only holds metadata and the digest that
points to a blob.

This document is for a second implementer and for an auditor.

## File location

`<archive root>/catalog.db`. The archive root must exist, and `catalog.db` must be a regular
file, not a link. Both `create` and `open` check this before they touch SQLite, with the same
checks as the blob store (`media_checks`).

SQLite floor: 3.38. `STRICT` needs 3.37 and `unixepoch()` needs 3.38. A test asserts
`sqlite_version()` is at least 3.38 and that `cipher_version` is not empty in encrypted mode.

## Keying

`CatalogKey<'vault>` has two cases: `Encrypted(&SecretBox<[u8; 32]>)` and `Plaintext`.
`UnlockedVault::catalog_key()` in `mailstore-core` returns the first for an encrypted vault,
built from the `db_key` subkey, and the second for a plaintext vault. The key is a vault
subkey, never the DEK and never the blob key.

Sequence on a new connection, encrypted mode:

1. The first statement is `PRAGMA key = "x'<64 hex digits>'"`. This is the SQLCipher raw key
   form: SQLCipher uses the 32 bytes as the cipher key and skips its own key derivation.
   The key is lowercase hex.
2. `PRAGMA cipher_version` must return a non-empty value. An empty result means the build
   links plain SQLite, which would ignore the key and write an unencrypted file. That case is
   `StoreError::CatalogUnencrypted`.
3. `SELECT count(*) FROM sqlite_schema` forces SQLCipher to read page 1. The error
   `SQLITE_NOTADB` here becomes `StoreError::CatalogKeyRejected`.

`CatalogKeyRejected` covers four cases that SQLite cannot tell apart: a wrong key, an
encrypted catalog opened in plaintext mode, a plain catalog opened in encrypted mode, and a
file that is not a database.

Plaintext mode runs no key statement and no cipher check.

## Pragmas

Applied after keying, on every connection:

| Pragma         | Value    | Why                                                                                                                                                       |
| -------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `journal_mode` | `DELETE` | No `-wal` or `-shm` side files. The archive can sit on removable media, and a copied folder must be self-contained. The value read back must be `delete`. |
| `synchronous`  | `FULL`   | A committed change survives power loss.                                                                                                                   |
| `foreign_keys` | `ON`     | The cascades in the schema depend on it. SQLite defaults to off.                                                                                          |
| `temp_store`   | `MEMORY` | Temporary tables and indexes never reach disk in clear text.                                                                                              |
| `busy_timeout` | `5000`   | A second connection waits up to 5 s for the write lock instead of failing at once.                                                                        |

`journal_mode=DELETE` returns a row, so it runs as a query.

## Create and open

`Catalog::create(archive_root, key)` is for archive creation only.

- If `catalog.db` exists and is initialized (`user_version > 0` or any entry in
  `sqlite_schema`), it fails with `StoreError::CatalogExists`.
- A file at `user_version` 0 with an empty schema is accepted and initialized. That is a
  zero-byte file or the leftover of an interrupted `create`.
- It creates the file, keys it, applies the pragmas and every migration. On Unix the file is
  created with mode `0600` before SQLite opens it, and the rollback journal inherits that
  mode. This matters in plaintext mode, where the file holds credentials in clear text.

The archive root may sit behind a link (the user picks it; on macOS even the temp directory
does). SQLite's no-follow flag rejects a link in any path component, so on Unix both functions
resolve the root with `canonicalize` first and open `catalog.db` inside the resolved directory.

Both functions refuse the archive when `catalog.db-journal`, `catalog.db-wal` or
`catalog.db-shm` exists and is a link, a junction, any reparse point or a special file
(`StoreError::UnexpectedEntry`). SQLite's no-follow open flag works only on Unix, so on
Windows this check is the only guard against a journal that redirects writes into another file.
The check runs before the open, so a swap between the check and the open remains possible
(same race class as the root check).

`Catalog::open(archive_root, key)` is for every other path.

- It opens without the create flag. A missing `catalog.db` is `StoreError::CatalogMissing`.
  It never creates an empty catalog.
- A file at `user_version` 0 is also `CatalogMissing`. `open` never applies migration 1, so
  it never builds a schema inside an empty or foreign database.
- It keys, applies the pragmas and migrates forward from the stored version.

`Catalog<'vault>` owns the connection and carries `PhantomData<&'vault ()>`. It cannot
outlive the borrow of the unlocked vault. When the session drops the `UnlockedVault`, every
`Catalog` must already be gone, or the code does not compile.

## Version gate and migrations

`PRAGMA user_version` holds the schema version. `MIGRATIONS` is an ordered list of SQL files
in `src/catalog/migrations/`; index plus one is the version.

- `user_version` greater than the number of migrations: `StoreError::CatalogTooNew { found,
supported }`. The file is not modified. A newer app wrote it; this build must not touch it.
- Otherwise each pending migration runs in its own transaction: `BEGIN IMMEDIATE`, the SQL,
  `PRAGMA user_version = N`, `COMMIT`. A failure rolls back that migration only. Earlier
  migrations stay committed and the error propagates, so the file is never left between two
  versions.
- The runner takes the migration list as an argument, so unit tests build a catalog at every
  prior version and inject a failing migration.

A migration file is append-only once released. Change the schema by adding a new file.
There are three migrations: v1 (schema), v2 (full-text index) and v3 (`folders.display_name`).

## Schema v1

All tables are `STRICT`. Timestamps are Unix seconds. Digests are 32-byte `BLOB`s with
`CHECK (length(digest) = 32)`. They are the plain SHA-256 (`MessageDigest`), never the keyed
blob file name, so the catalog stays valid if blob naming changes.

- `settings(key, value)`: key-value pairs, `key` is the primary key.
- `accounts`: one row per mail account. `last_sync_at` is null until the first sync.
  `use_tls` defaults to 1.
- `folders`: belongs to an account, deleted with it. `UNIQUE(account_id, path)`.
  `uid_validity` and `uid_next` track the IMAP state.
- `messages`: one row per distinct message. `digest` is unique. `length` is the raw RFC 5322
  length in bytes, at least 0, and it rebuilds the `MessageRef` on read. `to_addresses` and
  `cc_addresses` are JSON arrays in text, default `[]`. `indexed_at` is required.
- `placements`: a message in a folder with its IMAP `uid` and `uid_validity`. Deleted with
  its message or its folder. `UNIQUE(message_id, folder_id, uid)`. `flags` is a JSON array.
- `tombstones(digest, deleted_at)`: the digests the user deleted. `WITHOUT ROWID`, `STRICT`,
  `digest` is the primary key.
- `credentials(account_id, password)`: one password per account, deleted with it.
- `oauth_tokens(account_id, access_token, refresh_token, expires_at, scope)`: one token set
  per account, deleted with it. `expires_at` is the access token expiry as unix seconds,
  like `indexed_at`; `refresh_token` and `expires_at` are NULL when the provider sent none.
  The catalog API is `save_oauth_tokens` (insert or replace), `oauth_tokens` and
  `delete_oauth_tokens`; see `docs/architecture/oauth.md`.

Index for the folder listing: `placements_by_folder ON placements(folder_id, message_id)`
supplies the message ids of a folder. The listing sorts them by
`sent_at IS NULL, sent_at DESC, id DESC`, which `messages_by_sent_at ON messages(sent_at, id)`
does not serve.

Mapping from the legacy Electron app: `blob_path` is dropped, because the store derives the
path from the digest and the sealing mode. `size_bytes` becomes `length`.

Credentials and tokens live in the catalog, so they are encrypted with it. A plaintext vault
stores them in clear text; that is the cost of the plaintext mode.

## Schema v2

Migration 2 adds the full-text index. `message_text` is the only table that is written;
`message_fts` is derived from it. The one exception is `rebuild`, which runs the FTS5
`'rebuild'` command on `message_fts`.

- `message_text(message_id, subject, from_address, body_text, attachments_text)`: one row per
  indexed message. `message_id` is the primary key and references `messages(id)` with
  `ON DELETE CASCADE`. The four text columns are `NOT NULL DEFAULT ''`. `STRICT`.
- `message_fts`: an FTS5 virtual table over the same four columns, in external-content mode
  (`content = 'message_text'`, `content_rowid = 'message_id'`). The index stores no copy of the
  text. Tokenizer: `unicode61 remove_diacritics 2`, so matching ignores case and diacritics.
  `prefix = '2 3'` adds prefix indexes for 2- and 3-character prefixes, because the last
  search term is always a prefix query.

Three triggers on `message_text` keep the index in step. Insert adds the row to `message_fts`.
Delete sends the FTS5 `'delete'` command with the old values. Update sends `'delete'` with the
old values, then inserts the new ones. The `'delete'` command needs the exact old values, so a
write that bypasses `message_text` leaves the index wrong.

Rule: every write goes through `message_text`, never through `message_fts`, except the FTS5
`'rebuild'` command that `rebuild` runs on `message_fts`. A deleted message
removes its `message_text` row by cascade, and the delete trigger removes its index entries.

The migration backfills one row per existing message, with `subject` and `from_address` taken
from `messages` (null becomes `''`) and empty body and attachment text. A catalog that
migrates from v1 can search by subject and sender at once. The full text comes from `rebuild`
(see [Search](#search)).

There is no trigger on `messages`, by design: the schema has exactly the three triggers above.
A message added after migration 2 has no `message_text` row and is not searchable until the
sync path calls `index()` for it.

## Schema v3

Migration 3 adds `folders.display_name TEXT`, nullable, with no default. Null means the folder
shows its IMAP `path`. Sync never writes the column: `folder_record` updates `delimiter` only,
so a display name survives every sync. Only `set_folder_display_name` writes it.

## Tombstones

`Catalog::tombstones()` returns a `CatalogTombstones`, which implements the store's
`Tombstones` trait over the `tombstones` table.

- `contains` is a point lookup by digest.
- `insert` is `INSERT OR IGNORE` with `unixepoch()`, so it is idempotent and keeps the first
  deletion time.
- A SQLite failure is reported as `StoreError::Tombstones`.

Because the table is in the catalog, a deleted message stays deleted after a restart: `put`
of the same bytes returns `Stored::Tombstoned`. `MemoryTombstones` remains for tests.

## Search

`Catalog::search()` returns a `CatalogSearch`, which reads and writes the `message_text`
table and queries `message_fts`. Messages are identified by `MessageRef` (digest and length),
the same value the blob store takes.

- `index(digest, &MessageText) -> bool` upserts the text for the message with that digest.
  It returns `false` and writes nothing when no message has that digest. An empty `subject` or
  `from_address` keeps the value from `messages`; a non-empty one replaces it.
- `remove(digest) -> bool` deletes the text row. It returns `false` when there is none.
- `search(query, SearchPage { offset, limit }) -> SearchResults { messages, has_more }`.
- `rebuild(&BlobStore, &(impl TextExtractor + ?Sized)) -> RebuildReport`, so a
  `&dyn TextExtractor` is accepted.

`MessageText` has four fields, one per indexed column: `subject`, `from_address`, `body_text`
and `attachments_text`.

### Query escaping

The query is user input, so it never reaches FTS5 as an expression. `search` turns it into a
list of quoted terms:

1. Split on whitespace.
2. Remove control characters from each word.
3. Drop a word with no alphanumeric character.
4. Keep the first 32 words.
5. Wrap each word in double quotes and double any quote inside it.
6. Append `*` after the closing quote of the last term only.
7. Join with a space.

A space between terms is an implicit AND. `AND`, `OR`, `NOT`, `NEAR`, `:`, `^` and `-` are
literal text inside a quoted term, not operators. The last term is a prefix match, so `inv`
finds `invoice` while the user is still typing. If no term survives, `search` returns an empty
result without touching SQLite.

### Ranking and paging

Order is `bm25(message_fts, 8.0, 3.0, 1.0, 0.5)`, with weights for subject, sender, body and
attachments in that order. Ties break on `message_id` descending, so newer rows come first and
the order is stable between calls.

`limit` is capped at 200. `limit` 0 returns an empty result. `search` asks SQLite for
`min(limit, 200) + 1` rows and sets `has_more` when the extra row exists, then drops it. The
next page starts at `offset` plus the number of messages returned. Offset paging over a
changing index can skip or repeat a message; the caller re-runs the search after an index
change.

### Rebuild

`rebuild` re-extracts the text of every message in the catalog. It is the way to fill the
index after migration 2, and to repair it.

1. Open one `BEGIN IMMEDIATE` transaction, so the write lock is taken at the start.
2. Inside it, read every `(id, digest, length)` from `messages`, ordered by `id`.
3. For each message: open the blob with `BlobStore::open`, call `TextExtractor::extract` on
   the reader, then drain the rest of the reader into a sink. The drain makes the verified
   reader check the digest and length of bytes the extractor did not consume.
4. On success, upsert the `message_text` row and count it in `indexed`. As with `index`, an
   empty extracted `subject` or `from_address` keeps the value from `messages`.
5. On failure of that step (blob missing or unreadable, digest mismatch, extractor error),
   keep the existing row, push a `RebuildFailure { message, error }` to `failures`, and
   insert a fallback row if the message has none. The fallback has `subject` and
   `from_address` from `messages` and empty body text. It counts in `fallbacks`. An existing
   row, even a stale one, is never overwritten by a failure.
6. Run the FTS5 `'rebuild'` command to recreate the index from `message_text`.
7. Commit.

A SQLite failure outside step 3 aborts the rebuild, rolls the transaction back and returns
the error. A failure of one message never aborts the run. The transaction makes the rebuild
all or nothing, and it holds the write lock for the whole run. On a large archive that blocks
writers for a long time, and readers too once the page cache spills to the file
(`journal_mode` is `DELETE`), so run it as maintenance, not on the sync path.

`remove` is not sticky across a rebuild: a removed message that is still in `messages` gets its
row back from its blob on the next run.

### The `TextExtractor` contract

```rust
pub trait TextExtractor {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText>;
}
```

`mailstore_core::MimeAnalyzer` implements it (see `parse.md`). `mailstore-store` does not
parse MIME.

- `message` is the verified blob reader. It yields the raw RFC 5322 bytes.
- An error from the reader must propagate. Return the reader's `io::Error` unchanged; do not
  wrap it, do not replace it with a parse error and do not return partial text.
  `StoreError::from_read_error` recovers a store or vault failure only from the error's direct
  inner value, so a corrupt blob is reported as that failure and not as a generic I/O error.
- The extractor may stop reading early. The rebuild drains the remainder and fails the
  message if the blob does not verify.
- An `Err` from the extractor is a per-message failure (step 5). It is not fatal.

Out of scope: the store only indexes the strings it is given. `MimeAnalyzer` converts an
HTML-only body to text, so such a message has a searchable `body_text`. The result carries no
snippets or highlights.

## Write API

The sync engine writes accounts, folders, messages and placements through `Catalog`. None of
these calls takes or returns a `rusqlite` type.

`AccountId`, `FolderId` and `MessageRowId` wrap a row id. Each has `get() -> i64` and a public
constructor, `new(i64)`, so core can rebuild an id that comes from the UI. The catalog does
not trust that id: every read and purge call below answers `None`, `false` or an empty result
for a row that does not exist.

### Accounts and folders

- `add_account(&NewAccount) -> AccountId` inserts an `accounts` row.
- `folder_record(AccountId, path, delimiter) -> FolderRecord { id, mark }` inserts the folder
  when it is missing, with `uid_validity` 0 and `uid_next` 1. When it exists, it updates
  `delimiter` and keeps the mark. `FolderMark { uid_validity, uid_next }` is the stored
  watermark. The path is stored byte for byte, so spaces, non-ASCII text and the hierarchy
  delimiter round-trip.
- `mark_account_synced(AccountId, at)` sets `accounts.last_sync_at`. An unknown account changes
  no row and is not an error.

### Batch

`begin_batch() -> CatalogBatch` opens one `BEGIN IMMEDIATE` transaction on the catalog
connection, so the write lock is taken at once and `busy_timeout` applies. A deferred
transaction would fail a read-to-write upgrade with `SQLITE_BUSY` without waiting. Every call
below runs inside the batch.

Open one batch at a time, and make no other write through the same `Catalog` while a batch is
open. Any other write in that window (a user tombstone, a rebuild, a second `begin_batch`) runs
inside the batch's transaction: it is rolled back with it, or fails with "cannot start a
transaction within a transaction". Callers that share a `Catalog` must serialize access to it.

The sync does not keep a batch open across network time. `CatalogSink` reads with the plain
methods below while it fetches, queues its writes, and opens the batch only to write the queue
and the watermark, so the lock is held for milliseconds. Another connection (another account's
sync, a settings write) can begin a batch between two of the sync's batches.

Plain reads on `Catalog`, outside any batch:

- `message_row_id(&MessageDigest) -> Option<MessageRowId>` finds a committed message row.
- `placement_exists(MessageRowId, FolderId, uid) -> bool` says whether a placement is stored.
- `message_ref(MessageRowId) -> Option<MessageRef>` returns the digest and length of a row.
- `tombstones()` is also usable outside a batch.

- `tombstones()` returns a `CatalogTombstones` over the same transaction.
- `message_id(&MessageDigest) -> Option<MessageRowId>` finds an existing message row by digest
  and does not analyze anything.
- `record_message(&NewMessage) -> RecordedMessage { id, added }` finds the row by digest. When
  it exists, it writes nothing and returns `added: false`. Otherwise it inserts the `messages`
  row and then the `message_text` row, through the same SQL as `CatalogSearch::index`, and
  returns `added: true`. `subject` and `from_address` come from `MessageText`.
  `to_addresses` and `cc_addresses` are stored as JSON arrays. A zero-length message is an
  ordinary row with `length` 0.
- `record_placement(&NewPlacement) -> PlacementOutcome` is a plain upsert on
  `(message, folder, uid)`. A new key returns `Added`. An existing key gets new `uid_validity`,
  `flags` (a JSON array) and `fetched_at`, and returns `Updated`. It does not check
  tombstones. The caller must check `batch.tombstones().contains` first and record no placement
  for a tombstoned digest.
- `commit(FolderId, FolderMark)` writes the mark to `folders`, then commits. The rows and the
  watermark become visible together, so a crash never leaves a watermark ahead of its rows.
- `complete(FolderId, FolderMark)` writes the mark, then runs the rebind cleanup in the same
  transaction, then commits. The cleanup deletes the folder's placements whose `uid_validity`
  differs from the new mark, only for messages that also have a placement in that folder with
  the new `uid_validity`. A message placed only under the old `uid_validity` keeps its
  placement.
- Dropping a batch without calling `commit` or `complete` rolls back every row and the mark.

`commit` never runs the cleanup, so stale placements stay until a `complete`.

### `MessageAnalyzer`

```rust
pub trait MessageAnalyzer {
    fn analyze(&self, raw: &[u8]) -> (MessageMetadata, MessageText);
}
```

`mailstore-store` does not parse MIME. The production implementer is
`mailstore_core::MimeAnalyzer`, built on `mailstore-parse` (see `parse.md`). `CatalogSink`
calls `analyze` only for a digest that has no `messages` row, and passes both values to
`NewMessage`. The `mailstore-core` tests run on the production analyzer, wrapped in a counter.

`MessageMetadata` has `message_id`, `to_addresses`, `cc_addresses`, `sent_at` and
`has_attachments`. Its `Default` is empty.

### Accounts

Only core builds these inputs.

- `create_account(&NewAccount, password) -> AccountId` inserts the `accounts` row and the
  `credentials` row in one transaction. `add_account` stays for the sync engine tests and
  inserts no credential.
- `account(id) -> Option<AccountRecord>` and `accounts() -> Vec<AccountRecord>`, ordered by id.
  `AccountRecord` has `id`, `provider_id`, `display_name`, `kind`, `host`, `port`, `use_tls`,
  `username` and `last_sync_at`. It never holds the password.
- `update_account(id, &AccountChanges) -> bool` rewrites `display_name`, `host`, `port`,
  `use_tls` and `username`. `false` means the row does not exist. The provider is immutable.
- `credential(id) -> Option<SecretString>` reads the stored password.
- `create_oauth_account(&NewAccount, &OAuthTokenRecord) -> AccountId` inserts the `accounts`
  row and the `oauth_tokens` row in one transaction.
- `set_credential(id, password)` inserts or replaces the password.
- `delete_account(id) -> bool` deletes the row. `folders`, `placements`, `credentials` and
  `oauth_tokens` go by `ON DELETE CASCADE`. `messages` rows stay.

`use_tls` means implicit TLS. `1` is TLS from the first byte and `0` is STARTTLS. The schema
has no security column and plaintext IMAP cannot be stored.

### Settings

`get_setting(key) -> Option<String>` and `put_setting(key, value)`, an upsert into
`settings`. Core owns the key strings.

### Maintenance

- `counts() -> CatalogCounts` with the row counts of `accounts`, `folders`, `messages` and
  `placements`.
- `check_integrity(encrypted) -> IntegrityOutcome { problems }` runs `PRAGMA integrity_check`,
  and `PRAGMA cipher_integrity_check` when `encrypted` is true. Every row that is not `ok`
  counts as a problem. The count stops at 100 and no problem text is returned, because the
  text can quote row content.
- `vacuum()` runs `VACUUM`. It leaves no side file, so the checks in `keyed_connection.rs`
  still pass on the next open.

### Archive usage

`archive_usage(root) -> ArchiveUsage { catalog_bytes, blob_bytes }` is a free function. It
checks the archive root, reads the size of `catalog.db` and sums the regular files under
`blobs/`. It does not follow symbolic links.

## Read and purge API

The browsing commands (MAIL-65) read and delete through `Catalog`. None of these calls takes
or returns a `rusqlite` type.

### Folders

- `folders(AccountId) -> Vec<FolderEntry>` ordered by `path`. `FolderEntry { id, account,
path, delimiter, display_name }`. Core computes the parent from `path` and `delimiter`.
- `folder(FolderId) -> Option<FolderEntry>`.
- `set_folder_display_name(FolderId, Option<&str>) -> bool` returns `false` when the folder
  does not exist. `None` clears the name.
- `count_messages(FolderId, recursive) -> u64` counts distinct messages. With `recursive` it
  counts the folder and its descendants, and a message placed in two of them counts once.

### Descendant matching

A folder `f` is a descendant of `root` when both have the same account and
`substr(f.path, 1, length(root.path) + length(root.delimiter)) = root.path || root.delimiter`.
The root itself always matches. A root whose `delimiter` is empty has no descendants.

- The match uses `substr` and an equality, never `LIKE`, so `%`, `_` and `\` in a path are
  literal characters and need no escaping.
- The match uses the stored `delimiter` of the root. No `/` is hard-coded, so `INBOX.Sub`
  is a descendant of `INBOX` when the delimiter is `.`.
- The prefix includes the delimiter, so `INBOX` does not match `INBOX2`.

### Messages

- `messages_in_folder(FolderId, Option<MessageCursor>, limit) -> SummaryPage { messages,
has_more }` is a keyset listing. `MessageCursor { sent_at: Option<i64>, id }` is the sort key
  of the last row of the previous page. The query takes the folder's ids from
  `placements_by_folder`, keeps the rows after the cursor, and sorts them by
  `sent_at IS NULL, sent_at DESC, id DESC`: dated rows newest first, then undated rows by
  descending `id`. The sort runs over the folder's rows, so a page costs O(folder size);
  `messages_by_sent_at` does not serve it. `limit` is clamped to 1 to 200, and the query asks
  for `limit + 1` rows to set `has_more`.
- `message(MessageRowId) -> Option<MessageDetailRecord>` returns the summary columns plus the
  RFC 822 `message_id`, the `to` and `cc` address lists, `indexed_at` and the ids of every
  folder that holds the message, ordered by id.
- `search_summaries(query, SearchPage { offset, limit }) -> SummaryPage` runs the same query
  and escaping as `search`, and joins `messages` in the same statement, so a page is one query
  and keeps the rank order. A query with no searchable word returns an empty page.

### Purge

- `purge_message(MessageRowId) -> Option<MessageDigest>` returns `None` when the row does not
  exist. Otherwise one transaction inserts the digest into `tombstones`, then deletes the
  `messages` row. The delete cascades to `placements` and `message_text`, and the
  `message_text` delete trigger removes the FTS entry.
- `purge_folders(FolderId, delete_rows) -> Vec<MessageDigest>` works on the folder and its
  descendants in one transaction. A message is an orphan when it has a placement in the
  subtree and none outside it. Each orphan gets a tombstone and its row is deleted. Then the
  placements of every subtree folder are deleted, and the `folders` rows too when
  `delete_rows` is true. A message that is also placed outside the subtree stays. The result
  lists the digests of the orphans only.

The catalog never removes a blob file. Core does it after the commit, through `BlobStore::delete`
with the catalog tombstones. The order is: one catalog transaction, commit, then the blob
files. Core attempts every digest and never fails the command after the commit: a blob file
that cannot be removed (for example one held open by another program on Windows) stays on
disk, and the command still returns the number of digests purged. A crash between the commit
and the file removal does the same for the files not yet removed. Such orphan blob files waste
space and have no catalog row. In an encrypted archive they hold only ciphertext; in a
plaintext archive each is a bare zstd frame (see `blob-format.md`), so it still holds the
message. A later orphan sweep removes them. The reverse order would leave rows that point at
missing blobs. The second tombstone insert is a no-op (`INSERT OR IGNORE`).

## Errors

`StoreError` variants added for the catalog:

| Variant                                 | Meaning                                          |
| --------------------------------------- | ------------------------------------------------ |
| `CatalogMissing`                        | `open` found no file, or a file at version 0.    |
| `CatalogExists`                         | `create` found an initialized catalog.           |
| `CatalogKeyRejected`                    | Page 1 could not be read with this key and mode. |
| `CatalogUnencrypted`                    | Encrypted mode, but SQLCipher is not linked.     |
| `CatalogTooNew { found, supported }`    | The file is from a newer schema.                 |
| `Catalog(Box<dyn Error + Send + Sync>)` | Any other SQLite failure.                        |

The search API adds no variant. `index`, `remove`, `search` and a `rebuild` that aborts return
`StoreError::Catalog`. A per-message failure in `rebuild` is a `StoreError` inside
`RebuildFailure`, not a return value. `RebuildFailure.error` is `Io` (missing or unreadable
blob, or an extractor error), `DigestMismatch`, `Vault`, or a blob store error such as
`UnexpectedEntry`.

The write API adds no variant either. Every failure of `add_account`, `folder_record`,
`mark_account_synced` and the batch calls is `StoreError::Catalog`, except
`batch.tombstones()`: a failure of its `contains` or `insert` is `StoreError::Tombstones`.

`rusqlite` types never appear in the public API.

## Key hygiene limits

Hygiene is best effort. The `'vault` borrow is the real guard.

- The key statement is built in a `Zeroizing<String>` and dropped right after keying. A raw
  key `PRAGMA` cannot take a bound parameter, so the key has to travel as statement text.
- SQLite and SQLCipher keep their own copies of the key text while the connection is open: the
  prepared statement and the pragma argument. SQLCipher frees them without wiping unless
  `cipher_memory_security` is on, and it is off by default. Encrypted mode runs
  `PRAGMA cipher_memory_security = ON` before the key statement, so SQLite's allocator locks
  those buffers in memory and overwrites them on free. The setting is process-wide and cannot
  be turned off again. The `'vault` borrow ensures the connection cannot outlive the vault
  lock.
- If the keying statement fails in prepare, the internal rusqlite error briefly holds the
  statement text in a `String` that is not zeroized. It is dropped at once. The error
  returned to the caller is the constant message `catalog keying failed`, with no key in it.
- Key bytes are never logged, formatted into an error or printed with `Debug`. `CatalogKey`
  has no `Debug` implementation.
