# Blob format

Version 1 of a blob, the file that stores one mail message in the encrypted portable mail
archive. It is implemented by the `mailstore-vault` crate (`BlobWriter`, `BlobReader`,
`BlobName`). This document is for a developer who writes a second reader of the format or
audits this one. Where this text and the code disagree, the code in
`crates/mailstore-vault/src/` is the source of truth; report the difference.

## Purpose

A blob holds one message: the raw RFC 5322 bytes, compressed with zstd and, in encrypted
mode, sealed in fixed-size authenticated chunks. A blob is written and read as a stream.
Neither side holds the whole message in memory. The crate does not decide where a blob
lives on disk or how blobs are deduplicated; that belongs to the store (MAIL-28).

The blob key and the blob name key come from the DEK through the subkey derivation in
`vault-format.md` (`mailstore/v1/blob-key` and `mailstore/v1/blob-name-key`).

## Encrypted layout

An encrypted blob is a 24-byte header followed by one or more chunks.

| Offset | Size | Value |
|---|---|---|
| 0 | 4 | ASCII `MSBE` (`4d 53 42 45`) |
| 4 | 1 | Format version, `0x01` |
| 5 | 19 | Nonce prefix, random per blob |

The header is not encrypted. It is authenticated indirectly: the nonce prefix is part of
every chunk nonce, so a changed prefix makes every tag fail.

The payload is one zstd frame (level 3) split into chunks. Each chunk is sealed with
XChaCha20-Poly1305 under the blob key, using the STREAM construction with a 32-bit
big-endian counter (`StreamBE32` in the `aead-stream` crate). The writer emits exactly
one zstd frame. A reader may accept a sequence of frames (concatenated or skippable),
which is harmless in encrypted mode because only key holders can write.

| Item | Value |
|---|---|
| Plaintext chunk | 65536 bytes (the last chunk holds 0 to 65535 bytes) |
| Sealed chunk | plaintext plus a 16-byte tag, so 65552 bytes (the last chunk holds 16 to 65551 bytes) |
| Nonce, 24 bytes | nonce prefix (19), chunk counter as 4 bytes big-endian, last-chunk flag as 1 byte |
| Counter | starts at 0, increases by 1 per chunk |
| Last-chunk flag | `0x00` for every chunk except the last, `0x01` for the last |
| Associated data | the ASCII bytes `mailstore-blob/v1/` followed by the 16 bytes of the archive id |

The associated data is the same for every chunk. It binds a blob to its archive: a blob
copied into another archive fails authentication.

### Chunk rule

The writer collects compressed bytes. Each time it holds exactly 65536 bytes it seals them
as a non-last chunk. When the stream ends it seals the remainder as the last chunk. The
remainder can be empty.

When the compressed length is an exact multiple of 65536, the file therefore ends with a
last chunk of zero plaintext bytes, which is 16 bytes (the tag only). A reader must expect
this: a full 65552-byte chunk never ends the stream. The only valid end is a chunk with
the last-chunk flag set and verified.

An empty message still produces a blob: the 24-byte header plus one last chunk that seals
the zstd frame of empty input.

The counter is 32 bits. A blob of more than 2^32 chunks cannot be written; the writer
reports `BlobTooLarge`.

## Plaintext layout

A blob in a plaintext archive is a bare zstd frame (level 3). It has no header, no
chunks and no tag. The first four bytes are the zstd magic `28 b5 2f fd`. The plaintext
reader is a zstd decoder over the input; it can detect only what zstd detects. The writer
emits exactly one zstd frame; a reader may accept a sequence of frames (concatenated or
skippable).

Zstd level 3 is a writer choice. A reader does not depend on it: any valid zstd frame
decodes. Legacy (pre-v0.8) zstd formats are not supported.

## Mode selection

The mode of a blob comes from the archive (`mode` in `vault.json`), not from the blob
file. A plaintext file carries no header, so it cannot be told apart from a damaged
encrypted file. The caller must open each blob with the reader for the archive mode.

Reading a blob with the wrong mode never succeeds silently. The error depends on the
direction:

| Reader | Blob | Result |
|---|---|---|
| `BlobReader::plaintext` | encrypted | `io::Error` of kind `Other`, "Unknown frame descriptor", from zstd; no `VaultError` |
| `BlobReader::encrypted` | plaintext, 24 bytes or more | `BlobCorrupted` from `BlobReader::encrypted` (the magic is not `MSBE`) |
| `BlobReader::encrypted` | plaintext, fewer than 24 bytes | `BlobTruncated` from `BlobReader::encrypted` |
| `BlobReader::plaintext` | empty or cut file | `io::Error` of kind `UnexpectedEof`, "incomplete frame", from zstd |

A plaintext blob is short when the message is tiny or empty: the zstd frame of empty input
is 9 bytes with this writer. Such a blob read as encrypted reports `BlobTruncated`, not
`BlobCorrupted`.

## Names

A blob file name is derived from the SHA-256 digest of the message (the uncompressed
bytes).

| Mode | Name |
|---|---|
| Encrypted | HMAC-SHA256 keyed with the blob name key over the 32 digest bytes, as 64 lowercase hex characters |
| Plaintext | the 32 digest bytes as 64 lowercase hex characters |

The keyed name hides which messages an archive holds from someone who sees the file names
but has no key. Equal messages give equal names within one archive. Checking that a file
name matches its content is the job of the store (MAIL-28), not of this crate.

## Reader errors

`BlobReader::encrypted` reads the 24-byte header at once. Reading the chunks happens
later, in `read`. Errors of the encrypted reader are `io::Error` of kind `InvalidData`
that wrap a `VaultError`; read them with `err.get_ref()` and
`downcast_ref::<VaultError>()`.

The plaintext reader returns the `io::Error` of zstd as it is (for example kinds `Other`
and `UnexpectedEof`). Its errors are not `VaultError`. The table below applies to the
encrypted reader only.

| Condition | Error | When it fires |
|---|---|---|
| Fewer than 24 header bytes | `BlobTruncated` | `BlobReader::encrypted` |
| Magic is not `MSBE` | `BlobCorrupted` | `BlobReader::encrypted` |
| Version byte is not `1` | `UnsupportedBlobVersion(version)` | `BlobReader::encrypted` |
| Zero bytes where a chunk is expected (header only, or right after a full chunk) | `BlobTruncated` | `read` |
| 1 to 15 bytes where a chunk is expected | `BlobCorrupted` | `read` |
| Any tag failure: wrong key, wrong archive id, flipped bit, reordered or swapped chunks, cut inside the last chunk | `BlobCorrupted` | `read` |
| Bytes after the last chunk | `BlobCorrupted` | `read` |
| Zstd decoder reports end of data but the last chunk was never verified (defensive check; a conforming file cannot trigger it) | `BlobTruncated` | `read` |

The reader pulls up to 65552 bytes for each chunk. Bytes after the last chunk are pulled
into the same read as the last chunk, so its tag fails and the reader reports
`BlobCorrupted`.

A writer dropped without `finish` leaves a header and possibly full chunks but no last
chunk. The reader reports `BlobTruncated`.

Every reader failure is sticky. After `read` returns an error, later reads return the same
error. A failed reader never turns into a clean end of stream. A failure of the underlying
input (an I/O error) is sticky too: the first error is the original `io::Error`, and later
reads return an error of the same kind.

A damaged zstd frame inside authenticated data is reported by zstd as an ordinary
`io::Error`. It cannot happen for a blob this crate wrote.

## Trust

The output of a reader is untrusted until `read` returns 0. Chunk n is authenticated
before its plaintext is returned, but a reader cannot know that the stream is complete
until it has verified the last chunk. A caller that stops early, or that gets an error,
must discard everything it received.

The last chunk is exposed only after the reader has verified it and found no bytes after
it.

## Memory that is not wiped

Plaintext chunk buffers and the decrypted chunk are held in `Zeroizing` buffers and wiped
when replaced or dropped. The internal buffers of the zstd encoder and decoder hold
plaintext and are not wiped. This is a known gap, tracked by MAIL-55.

## Versioning

The version byte is independent of the vault version in `vault.json`. Any change to the
header layout, the chunk size, the associated data, the nonce layout or the compression
needs a new version byte. A reader must reject a version it does not know with
`UnsupportedBlobVersion`.

## Tests that pin the format

- `tests/blob_name.rs` holds name vectors computed with an independent HMAC
  implementation.
- `file_decrypts_with_reference_stream_construction` in `tests/blob_stream.rs` decrypts a
  written blob with `aead-stream` directly, using the nonce prefix from the header and the
  associated data above, and checks the zstd output. It fixes the layout without using
  the reader.
- `tests/blob_stream.rs` also covers the error table except the row "Zstd decoder reports
  end of data but the last chunk was never verified", which has no distinct test. It
  covers sticky failures, the empty last chunk, the plaintext layout and reads with the
  wrong mode.
- `tests/blob_large.rs` streams 100 MiB through the writer and the reader with no
  whole-input buffer.
- `golden_blob_v1_decodes` in `tests/blob_vectors.rs` opens the fixture
  `tests/vectors/blob-v1.hex`, a blob written once and stored as lowercase hex.

### Test vectors

A second implementation can check itself against these values.

- DEK: `000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f`
- Archive id: `a0a1a2a3a4a5a6a7a8a9aaabacadaeaf`
- Blob key: `1234302c749cd008b7c9ef7f0ed0efe5c53261378a4d0ff770eb581415c3b8b8`
- Blob name key: `856ccd1cf7edf43020a2164912650a0595ad3929e583ea71ca20d040a39e5bb0`
- Message: the bytes of `From: a@example.com\r\n\r\nhello\r\n` (30 bytes).
- Fixture `tests/vectors/blob-v1.hex`: the encrypted blob of that message, 79 bytes.
  The header is `MSBE`, version `01`, then the nonce prefix
  `21ce787fc0ea9698d2f330cd27d0a9d6b3c302` (`file[5..24]`).
- Name vector 1: message digest SHA-256 of the empty input,
  `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`; keyed name
  `6be5fe6f5e3641db8222f6822c3255b36db6371cbec8f8008e392f3f60654939`.
- Name vector 2: message digest SHA-256 of the message above,
  `8f4c896b201118e92b6d899fed8c2b5b60dcfc8bfb8dfa3cd1ec08dc6033988d`; keyed name
  `eaeb3f92aacb4e37497fbaa2f1895e3e644360238529733339c5a707167a5c89`.
