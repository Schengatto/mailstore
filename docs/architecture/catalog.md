# Catalog

The catalog is the archive's index: accounts, folders, message metadata, placements,
tombstones and credentials. It is one SQLite file, encrypted with SQLCipher when the vault is
encrypted. It lives in `mailstore-store`, module `catalog`. Message bytes stay in the blob
store; the catalog only holds metadata and the digest that points to a blob.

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

| Pragma | Value | Why |
| --- | --- | --- |
| `journal_mode` | `DELETE` | No `-wal` or `-shm` side files. The archive can sit on removable media, and a copied folder must be self-contained. The value read back must be `delete`. |
| `synchronous` | `FULL` | A committed change survives power loss. |
| `foreign_keys` | `ON` | The cascades in the schema depend on it. SQLite defaults to off. |
| `temp_store` | `MEMORY` | Temporary tables and indexes never reach disk in clear text. |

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
  per account, deleted with it.

Indexes for keyset pagination: `placements_by_folder ON placements(folder_id, message_id)`
and `messages_by_sent_at ON messages(sent_at, id)`.

Mapping from the legacy Electron app: `blob_path` is dropped, because the store derives the
path from the digest and the sealing mode. `size_bytes` becomes `length`.

Credentials and tokens live in the catalog, so they are encrypted with it. A plaintext vault
stores them in clear text; that is the cost of the plaintext mode.

## Tombstones

`Catalog::tombstones()` returns a `CatalogTombstones`, which implements the store's
`Tombstones` trait over the `tombstones` table.

- `contains` is a point lookup by digest.
- `insert` is `INSERT OR IGNORE` with `unixepoch()`, so it is idempotent and keeps the first
  deletion time.
- A SQLite failure is reported as `StoreError::Tombstones`.

Because the table is in the catalog, a deleted message stays deleted after a restart: `put`
of the same bytes returns `Stored::Tombstoned`. `MemoryTombstones` remains for tests.

## Errors

`StoreError` variants added for the catalog:

| Variant | Meaning |
| --- | --- |
| `CatalogMissing` | `open` found no file, or a file at version 0. |
| `CatalogExists` | `create` found an initialized catalog. |
| `CatalogKeyRejected` | Page 1 could not be read with this key and mode. |
| `CatalogUnencrypted` | Encrypted mode, but SQLCipher is not linked. |
| `CatalogTooNew { found, supported }` | The file is from a newer schema. |
| `Catalog(Box<dyn Error + Send + Sync>)` | Any other SQLite failure. |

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
