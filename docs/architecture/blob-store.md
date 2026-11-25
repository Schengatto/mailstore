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

1. Check that the archive root exists and is a directory. A missing root gives
   `ArchiveUnavailable`. Create `blobs/` if it is missing, one level only: the store never
   creates the root or its parents.
2. Create a temporary file `tmp-*.partial` directly in `blobs/`.
3. Copy the message through a hashing reader into the blob writer on that file.
4. Finish the writer and call `sync_all` on the temporary file.
5. If the digest has a tombstone, drop the temporary file and return `Tombstoned`.
6. If the target already exists, drop the temporary file and return `Existing`.
7. Create the shard directory if it is missing, one level only, and rename the temporary
   file to `<name>.msb` without replacing an existing file. If the target appeared in
   between, return `Existing`.
8. On Unix, call `sync_all` on the shard directory, and on `blobs/` when the shard
   directory is new. On Windows a directory fsync does nothing and the rename is not
   write-through, so the store opens the new `.msb` for writing, without truncating it, and
   calls `sync_all` on it. That flushes the new directory entry.

If the input fails halfway, the error is returned, the temporary file is deleted and
`finish` is never called. No `.msb` file is created.

If the fsync of step 8 fails, `put` returns an error although the blob is already
published. A retry returns `Existing`, so nothing is lost and nothing is duplicated.

Temporary files hold only what the writer produced. In encrypted mode that is ciphertext.
The rule of the port spec against a temporary directory on the archive media is about
plaintext attachments. Those use the session temporary directory
(`temp_attachment_path`), not this store.

## Media checks

The archive sits on removable media. Someone can change the media while the app is not
running, so the store trusts no entry under the root.

Every operation (`put`, `contains`, `open`, `delete`, `sweep_temp_files`) first checks
that the archive root exists and is a directory. A missing root gives
`ArchiveUnavailable`. On Windows an empty card reader (`ERROR_NOT_READY`) or a drive letter
that is gone (`ERROR_INVALID_DRIVE`) also gives `ArchiveUnavailable`. This stops a write to
an empty mount point, or to another drive that took the same drive letter, where the
archive folder is missing. A root that exists but is not a directory gives
`UnexpectedEntry`.

The user picks the root, so the root check follows links: a symbolic link, a junction or a
Windows folder mount point is accepted as root when it leads to a directory. A root that is
a link to a network share makes Windows connect to that share. This is the same NTLM
exposure as below the root, so the root must be a folder the user trusts. A missing
`blobs/` under an existing root is an empty archive: `contains` is false, `open` gives a
not found I/O error, `delete` records the tombstone and the sweep removes nothing. `delete`
checks the root before it records the tombstone.

Entries below the root are checked with `symlink_metadata`, which never follows a link.
`blobs/` and the shard directory must be real directories. A `.msb` file must be a regular
file. Anything else gives `UnexpectedEntry`: a symbolic link, a Windows junction or other
reparse point, a FIFO, a socket, a device, or a directory in place of a file. The error
message carries no path.

These rules close three attacks. A FIFO in place of a `.msb` would block `open` forever
while the session is borrowed, so the idle lock would never fire. A link to a network
share would make Windows connect to that share and send the user's NTLM hash. A junction
for `blobs/` or a shard would send writes somewhere else.

`open` checks the entry, opens it and then checks the opened handle again. On Windows it
opens with `FILE_FLAG_OPEN_REPARSE_POINT`, so a link swapped in between is opened as the
link itself and rejected. `delete` removes a `.msb` link as a link and never follows it.

Residual risk: on Unix, an attacker who changes the media while the app runs can swap an
entry between the check and the open. The check of the opened handle catches a link to
anything but a regular file. The Unix open uses `O_NOFOLLOW | O_NONBLOCK`, so a FIFO
swapped in at that moment does not block `open` and is rejected. This race is not closed.

## Crash recovery

A crash or a removed drive can leave a `tmp-*.partial` file. It is invisible: readers and
`contains` look only at `.msb` names.

`sweep_temp_files` removes every regular `tmp-*.partial` file directly in `blobs/` and
returns how many it removed. Links and directories with that name are left alone. A file
that disappears during the sweep is skipped and not counted. A missing `blobs/` directory
gives zero.

The sweep is safe only when no `put` is in flight. Given the temporary file of a running
`put`, the sweep deletes it or, on Windows, fails on the open file. Call it once, after
taking the single-writer lock and before any `put`. `ArchiveLock::acquire` and
`ArchiveLock::take_over` run it (see `archive-lock.md`).

## Tombstones

A tombstone records that the user deleted a digest. `put` checks tombstones after hashing
and returns `Tombstoned` without creating a blob.

`delete` records the tombstone first, then removes the blob file. A blob that is already
missing is not an error, so `delete` is idempotent and also works for a digest that was
never stored.

Tombstones are the `Tombstones` trait. `MemoryTombstones` is the in-memory implementation.
The catalog persists them in its `tombstones` table (`catalog.md`) through
`Catalog::tombstones()`. A persistent implementation reports its own failures as
`StoreError::Tombstones`. `StoreError` is `non_exhaustive`, so new variants do
not break callers.

## Verification on read

`open` returns a reader that hashes the content while it is read. At the end of the stream
the hash is compared with the requested digest and the byte count with the requested
length. A mismatch is an `InvalidData` error that carries `StoreError::DigestMismatch`.
`StoreError::from_read_error` turns it back into the store error, and also turns a
`VaultError` from the blob reader into `StoreError::Vault`.

This protects against a swapped or renamed file. The blob additional data binds only the
archive id (`blob-format.md`), so another valid blob of the same archive decrypts without
error. The store catches it because the digest does not match the name it asked for.

As in `blob-format.md`, the output of the reader is untrusted until `read` returns 0. After
a mismatch, further reads with a non-empty buffer keep failing; they never return 0.

A caller must not act on a partial read. It must not display, index or export bytes before
the reader reports the end of the stream. A swapped blob of the same archive decrypts
cleanly and is caught only at the end. A blob format v2 that binds the blob name into the
additional data is a separate follow-up task.

The reader carries the lifetime of the `BlobSealing` that opened it. In encrypted mode it
holds the blob key, so it cannot outlive the borrow of the unlocked vault. The compiler
refuses to lock the session while a reader is still alive.

`put` counts the bytes it reads and returns a `MessageRef`, the digest and the raw length
of the message. `open` takes a `MessageRef`. In both modes each read asks for at most
one byte more than the bytes still expected, and the reader fails with `DigestMismatch`
as soon as the output passes `length`. A blob that is too long therefore fails after at
most `length + 1` bytes, and a crafted zstd frame cannot expand without bound.
A stream that ends before `length` bytes also fails with `DigestMismatch`. The catalog
stores the length of every message and rebuilds the `MessageRef` on read.

## Out of scope

- Placements and their reference count. The catalog and the sync tasks decide when a
  folder removal really deletes a blob.
- Garbage collection of unreferenced blobs.
- The archive lock file (MAIL-23, see `archive-lock.md`). The store assumes a single writer.
