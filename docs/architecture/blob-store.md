# Blob store

This document describes how `mailstore-store` keeps blobs on the archive media. It is
written for a developer who builds a second reader or writer, and for an auditor. The
byte layout of a single blob is in `blob-format.md`. The key hierarchy is in
`vault-format.md`. Where this text and the code disagree, the code in
`crates/mailstore-store/src/` is the source of truth; report the difference.

## Purpose

Every archived message is stored once, whatever number of folders hold it. A message the
user deleted must not come back on the next sync. A crash or a removed drive in the middle
of a write must never leave a file that looks like a valid blob but is partial.

The store knows nothing about folders, placements or the catalog. It stores, finds, reads
and deletes whole messages by digest.

## Layout

Blobs live under the archive root:

```
<root>/blobs/<2>/<name>.msb
<root>/blobs/tmp-<random>.partial
```

`<name>` is the blob name from `blob-format.md`. `<2>` is its first two characters. All
names are ASCII. A `.msb` file is complete by construction: it appears only through the
publication steps below.

## Names and dedup key

The dedup key is the plain SHA-256 of the raw RFC 5322 message, computed by the store while
it reads the input. The writer in `mailstore-vault` does not hash.

| Mode | Blob name |
|---|---|
| Encrypted | `BlobName::keyed`, an HMAC of the digest under the blob name key |
| Plaintext | `BlobName::plain`, the lowercase hex of the digest |

The same message in the two modes gets two different names. Inside one archive the same
message always gets the same name, so a second `put` finds the first.

The caller picks the mode with `BlobSealing`. The core crate lends the keys from an
unlocked vault through `UnlockedVault::blob_sealing`; the store never holds a DEK.

## Publication

`put` takes a message as a stream. It never holds the whole message in memory.

1. Create `blobs/` if it is missing.
2. Create a temporary file `tmp-*.partial` directly in `blobs/`.
3. Copy the message through a hashing reader into the blob writer on that file.
4. Finish the writer and call `sync_all` on the temporary file.
5. If the digest has a tombstone, drop the temporary file and return `Tombstoned`.
6. If the target already exists, drop the temporary file and return `Existing`.
7. Create the shard directory and rename the temporary file to `<name>.msb` without
   replacing an existing file. If the target appeared in between, return `Existing`.
8. On Unix, call `sync_all` on the shard directory, and on `blobs/` when the shard
   directory is new. On Windows this step does nothing.

If the input fails halfway, the error is returned, the temporary file is deleted and
`finish` is never called. No `.msb` file is created.

If the fsync of step 8 fails, `put` returns an error although the blob is already
published. A retry returns `Existing`, so nothing is lost and nothing is duplicated.

Temporary files hold only what the writer produced. In encrypted mode that is ciphertext.
The rule of the port spec against a temporary directory on the archive media is about
plaintext attachments. Those use the session temporary directory
(`temp_attachment_path`), not this store.

## Crash recovery

A crash or a removed drive can leave a `tmp-*.partial` file. It is invisible: readers and
`contains` look only at `.msb` names.

`sweep_temp_files` removes every `tmp-*.partial` file directly in `blobs/` and returns how
many it removed. A file that disappears during the sweep is skipped and not counted. A
missing `blobs/` directory gives zero.

The sweep is safe only when no `put` is in flight, because it would delete the temporary
file of a running `put`. Call it once, after taking the single-writer lock and before any
`put`. The `.lock` task wires this.

## Tombstones

A tombstone records that the user deleted a digest. `put` checks tombstones after hashing
and returns `Tombstoned` without creating a blob.

`delete` records the tombstone first, then removes the blob file. A blob that is already
missing is not an error, so `delete` is idempotent and also works for a digest that was
never stored.

Tombstones are the `Tombstones` trait. `MemoryTombstones` is the in-memory implementation.
The catalog will persist them in a table.

## Verification on read

`open` returns a reader that hashes the content while it is read. At the end of the stream
the hash is compared with the requested digest. A mismatch is an `InvalidData` error that
carries `StoreError::DigestMismatch`. `StoreError::from_read_error` turns it back into the
store error, and also turns a `VaultError` from the blob reader into `StoreError::Vault`.

This protects against a swapped or renamed file. The blob additional data binds only the
archive id (`blob-format.md`), so another valid blob of the same archive decrypts without
error. The store catches it because the digest does not match the name it asked for.

As in `blob-format.md`, the output of the reader is untrusted until `read` returns 0. After
a mismatch, further reads keep failing; they never return 0.

## Out of scope

- Placements and their reference count. The catalog and the sync tasks decide when a
  folder removal really deletes a blob.
- Garbage collection of unreferenced blobs.
- The archive lock file. The store assumes a single writer.
- Persistent tombstones.
