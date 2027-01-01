# Legacy reader

`mailstore-legacy` reads the data folder of the Electron app (`Schengatto/mailstore-linux`).
It is read-only: nothing is created, changed or removed in that folder.

## What it reads

| Path under the data folder | Content |
|---|---|
| `archives/<name>/catalog.db`, `catalog.db-wal` | plain SQLite catalog |
| `archives/<name>/blobs/<2 hex>/<sha256>.eml` | raw RFC822 messages, one folder tree per archive |
| `credentials.json` | plain credentials, version 1 |
| `credentials.enc` | encrypted credentials; wins when both files exist |

- `LegacyDataDir` lists and opens archives and reads credentials. Archive names match
  `^[a-zA-Z0-9_-]+$`; other entries and folders without a `catalog.db` file are skipped.
- `LegacyArchive` returns accounts, folders, messages, placements, tombstones and message
  bytes. The `settings` table and the search index are not read.
- Schema versions 1 to 3 are accepted (`schema_version` table). Before version 3 there are
  no tombstones.
- Account ids are local to one catalog, while the credentials files are shared by all
  archives of the data folder.

## Snapshot rule

The source catalog is never opened by SQLite. `catalog.db` and `catalog.db-wal` are copied
into a private temporary folder, which is removed when the archive is dropped, and the copy
is opened with `query_only`. The `-shm` file is not copied. The legacy app may be running:
size and modification time of both files are compared before and after the copy, and the
copy is retried three times.

The temporary copy holds unencrypted mail metadata. A process that is killed leaves it
behind in the system temporary folder.

## Verification

- A blob path is built only from the validated content hash; the stored `blob_path` is never
  used for I/O.
- Blob bytes are returned only when their SHA-256 equals the content hash.
- Links, reparse points and special files are refused for every entry below the data folder.

## Encrypted credentials

`MSELCR02` magic, 32-byte salt, scrypt `N`, `r`, `p` as little-endian `u32`, 12-byte IV,
AES-256-GCM ciphertext, 16-byte tag, no associated data. The parameters are checked before
the key derivation runs.

## Limits

| Limit | Value |
|---|---|
| `catalog.db` and WAL together | 4 GiB |
| one message blob | 256 MiB |
| one credentials file | 1 MiB |
| scrypt `N` | power of two, 2 to 2^20 |
| scrypt `r`, `p` | 1 to 32, 1 to 16 |
| scrypt memory (`128 * N * r`) | 256 MiB |

## Errors

`LegacyError` carries no password, decrypted text or mail content. A bad list or number
names its table and column. One bad row fails the whole listing.
