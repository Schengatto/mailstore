# MAIL-21: encrypted blob streams with HMAC-derived names

## Intent

Every archived message is stored as one blob file. In encrypted mode no plaintext reaches
the archive media, and the file name must not reveal which message it holds. This task
delivers the blob codec and the name derivation in `mailstore-vault`; the store that
lays files out on disk and deduplicates them is MAIL-28.

## Goals

- Streaming writer and reader, so a 100 MB message never needs two full copies in memory.
- Truncation, chunk reorder, bit-flip, wrong key, wrong archive id, trailing bytes and an
  unknown header version are all detected on read.
- Plaintext mode writes a bare zstd frame.
- Names are stable and pinned by known-answer tests.

## Non-goals

- `blobs/xx/` directory layout, dedup, atomic rename, name-to-content check (MAIL-28).
- Key commitment, `mode` downgrade protection, wiping zstd's internal buffers (MAIL-55).
- Lock/session state (MAIL-22).

## Approaches

1. **`aead-stream` STREAM BE32 over zstd, streaming `Write`/`Read` (chosen).** RustCrypto's
   own STREAM construction, same `aead` 0.6 generation as `chacha20poly1305` 0.11. One pass,
   bounded memory, no custom primitive (port design 6.2).
2. Hand-rolled STREAM (nonce prefix || counter || last flag). Same bytes on disk, but a
   custom primitive the port design forbids.
3. Whole-message AEAD in memory. Simplest, but a 100 MB message costs several full copies
   and the 64 KiB chunking asked by the task disappears.

Binding the blob name into the AD was considered and dropped: the name is derived from the
SHA-256 of the whole plaintext, so it would force two passes (or a temp file) before the
first chunk is written. The store (MAIL-28) can instead recompute the name while reading
and reject a swapped file; that is recorded on MAIL-28.

## Design

### Encrypted file

```
header (24 bytes) = "MSBE" (4) || version 0x01 (1) || STREAM nonce prefix (19, random)
chunks            = STREAM BE32 chunks, XChaCha20-Poly1305, key = blob-key subkey
```

- Plaintext of the stream is the zstd frame (level 3) of the raw message.
- Each chunk encrypts exactly 65536 bytes of that frame and carries a 16-byte tag, so a
  full chunk is 65552 bytes on disk.
- The last chunk (STREAM last flag set) is always shorter than 65536 bytes of input, and
  may be empty (16 bytes on disk). A frame whose length is a multiple of 65536 ends with
  an empty last chunk. So a file that ends right after a full chunk is truncated.
- AD of every chunk: `b"mailstore-blob/v1/"` || archive id (16 raw bytes).
- Reader: checks magic, then version (unknown version: `UnsupportedBlobVersion`), reads
  65552 bytes at a time; a full read is a middle chunk, a short read is the last chunk.
  EOF after a full chunk: `BlobTruncated`. Bytes after the last chunk, or any tag
  failure: `BlobCorrupted`.
- Decrypted chunk buffers are `Zeroizing`.

### Plaintext file

A bare zstd frame (level 3), no header. The reader is a plain zstd decoder.

### Names

- Encrypted: 64 lowercase hex chars of HMAC-SHA256(blob-name-key, SHA-256(raw message)).
- Plaintext: 64 lowercase hex chars of SHA-256(raw message).
- Input is the 32-byte digest the caller already computed for dedup.

### API sketch (the builder may refine names)

- `BlobName::keyed(&Subkeys, &[u8; 32])`, `BlobName::plain(&[u8; 32])`, `as_str()`.
- `BlobWriter<W: Write>`: `encrypted(out, &Subkeys, &ArchiveId)`, `plaintext(out)`,
  implements `Write`, `finish() -> Result<W, VaultError>` writes the last chunk.
- `BlobReader<R: Read>`: `encrypted(input, &Subkeys, &ArchiveId)`, `plaintext(input)`,
  implements `Read`. Errors come out as `io::Error` with kind `InvalidData` wrapping the
  `VaultError` variant, so callers can downcast.
- New `VaultError` variants: `BlobCorrupted`, `BlobTruncated`, `UnsupportedBlobVersion(u8)`,
  `BlobIo` only if needed by `finish`.

### Dependencies

`aead-stream` 0.6 (feature `alloc`), `hmac` 0.13 (already in the lock via `hkdf`),
`zstd` 0.14. dev-profile `opt-level = 3` for `chacha20`, `poly1305` and `zstd-sys` if the
100 MB test is slow in debug, like `argon2` today.

### Spec

`docs/architecture/blob-format.md`: layout, chunking rule, AD, names, errors, test vectors,
versioning (blob format version is independent of `vault.json` version; any change to the
layout, chunk size or AD needs a new version byte).

## Left to the builder

Internal module split under the 180-line file limit, exact error mapping inside `Read`,
how the 100 MB test generates incompressible input without holding it twice.
