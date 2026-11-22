# MAIL-21 Encrypted Blob Streams Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Streaming blob codec (zstd + XChaCha20-Poly1305 STREAM, or zstd only in plaintext mode) and HMAC-derived blob names in `mailstore-vault`.

**Architecture:** `BlobWriter` = zstd encoder writing into a `ChunkSealer` (64 KiB STREAM BE32 chunks); `BlobReader` = zstd decoder reading from a `ChunkOpener`. Plaintext mode drops the chunk layer. `BlobName` derives the file name from the SHA-256 the caller already computed.

**Tech Stack:** Rust 2024, `aead-stream` 0.6 (`alloc`), `chacha20poly1305` 0.11, `hmac` 0.13, `sha2` 0.11, `zstd` 0.14, `zeroize`.

**Spec:** `docs/superpowers/specs/2026-11-22-mail-21-blob-streams-design.md`

## Global Constraints

- Coding standard `docs/architecture/clean-code.md` is binding: file 180 lines, function 40, complexity 10, nesting 3, params 4; no `unwrap`/`expect` outside tests; `clippy -D warnings`; no code comments (`source-guard.json` allowlist is empty).
- English identifiers only.
- No custom crypto primitive: STREAM comes from `aead-stream` (`EncryptorBE32` / `DecryptorBE32` over `XChaCha20Poly1305`).
- Header: `b"MSBE"` || `0x01` || 19-byte random nonce prefix = 24 bytes.
- Chunk input size `65536`; full chunk on disk `65552`; last chunk input `< 65536`, may be empty.
- AD of every chunk: `b"mailstore-blob/v1/"` || archive id (16 raw bytes).
- zstd level `3`.
- Names: 64 lowercase hex chars. Encrypted: HMAC-SHA256(blob-name-key, sha256). Plaintext: the sha256 itself.
- Errors surface as `std::io::Error` of kind `InvalidData` wrapping a `VaultError` (`io::Error::new(ErrorKind::InvalidData, VaultError::X)`).
- Run only the tests you wrote or changed, once at the end of each task: `cargo test -p mailstore-vault --test <name>`. No full suite, no lint pass per task (CI is the gate). Read files with Read offset/limit or Grep, never `cat`/`sed` through the shell.

## Review Focus

1. Frame length an exact multiple of 65536: the writer must emit an empty last chunk, and the reader must not stop before verifying it. Test: `exact_chunk_multiple_round_trips_and_ends_with_empty_last_chunk` (Task 2).
2. zstd decoder stops at frame end without pulling the last chunk: `BlobReader` must, when the decoder returns 0, require the opener to have verified its last chunk. Test: `truncated_after_full_chunk_is_rejected` with a frame that ends exactly at a chunk boundary (Task 2).
3. Writer dropped without `finish`: the file has no last chunk and must read as `BlobTruncated`. Test: `writer_dropped_without_finish_reads_as_truncated` (Task 2).
4. Bytes appended after the last chunk: `BlobCorrupted`, not silently ignored. Test: `trailing_bytes_are_rejected` (Task 2).
5. A 0-byte file or a header shorter than 24 bytes: `BlobTruncated`, no panic. Test: `short_header_is_truncated` (Task 2).

---

### Task 1: Blob names

**Files:**
- Create: `crates/mailstore-vault/src/blob_name.rs`
- Modify: `crates/mailstore-vault/src/lib.rs` (add `mod blob_name;`, `pub use blob_name::BlobName;`)
- Modify: `crates/mailstore-vault/Cargo.toml` (add `hmac = "0.13.0"`, `sha2` already present)
- Test: `crates/mailstore-vault/tests/blob_name.rs`

**Interfaces:**
- Consumes: `Subkeys::blob_name_key() -> &SecretBox<[u8; 32]>` (`src/keys.rs:46`).
- Produces:
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct BlobName(String)`
  - `BlobName::keyed(subkeys: &Subkeys, message_sha256: &[u8; 32]) -> BlobName`
  - `BlobName::plain(message_sha256: &[u8; 32]) -> BlobName`
  - `BlobName::as_str(&self) -> &str`

- [ ] **Step 1: Write the tests** in `tests/blob_name.rs`. Reuse the known DEK/archive id helpers of `tests/subkeys.rs:4-10` (blob-name-key `856ccd1c…5bb0`).

```rust
#[test]
fn keyed_name_matches_independent_hmac_vectors() {
    let subkeys = derive_subkeys(&known_dek(), &known_archive_id()).unwrap();
    assert_eq!(
        BlobName::keyed(&subkeys, &sha256(b"")).as_str(),
        "6be5fe6f5e3641db8222f6822c3255b36db6371cbec8f8008e392f3f60654939"
    );
    assert_eq!(
        BlobName::keyed(&subkeys, &sha256(b"From: a@example.com\r\n\r\nhello\r\n")).as_str(),
        "eaeb3f92aacb4e37497fbaa2f1895e3e644360238529733339c5a707167a5c89"
    );
}

#[test]
fn plain_name_is_lowercase_hex_sha256() {
    assert_eq!(
        BlobName::plain(&sha256(b"")).as_str(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
```

`sha256` is a test helper over `sha2::Sha256::digest`. Vectors computed with Python `hmac`/`hashlib`.

- [ ] **Step 2: Implement `blob_name.rs`.** `Hmac<Sha256>::new_from_slice(key.expose_secret())` cannot fail for a 32-byte key; avoid `expect` by using `KeyInit::new(key.expose_secret().into())`. Hex via `base16ct::lower::encode_string`.
- [ ] **Step 3: Run** `cargo test -p mailstore-vault --test blob_name`. Expected: 2 passed.
- [ ] **Step 4: Commit** `feat(vault): derive blob names from HMAC-SHA256 of the message digest`.

---

### Task 2: Encrypted blob stream

**Files:**
- Create: `crates/mailstore-vault/src/blob_header.rs` (constants, header encode/parse, AD builder)
- Create: `crates/mailstore-vault/src/chunk_sealer.rs` (`ChunkSealer<W: Write>`)
- Create: `crates/mailstore-vault/src/chunk_opener.rs` (`ChunkOpener<R: Read>`)
- Create: `crates/mailstore-vault/src/blob_writer.rs`, `crates/mailstore-vault/src/blob_reader.rs`
- Modify: `crates/mailstore-vault/src/error.rs` (new variants), `src/lib.rs` (`pub use` writer/reader)
- Modify: `crates/mailstore-vault/Cargo.toml` (`aead-stream = { version = "0.6.0", features = ["alloc"] }`, `zstd = "0.14.4"`)
- Modify: root `Cargo.toml`: `[profile.dev.package.chacha20]`, `[profile.dev.package.poly1305]`, `[profile.dev.package.zstd-sys]` with `opt-level = 3`, next to the existing `argon2` entry
- Test: `crates/mailstore-vault/tests/blob_stream.rs`

**Interfaces:**
- Consumes: `Subkeys::blob_key()`, `ArchiveId::as_bytes()`, `crate::random::random_bytes::<19>()`.
- Produces:
  - `VaultError::BlobCorrupted` ("blob is corrupted or belongs to another archive"), `VaultError::BlobTruncated` ("blob is truncated"), `VaultError::UnsupportedBlobVersion(u8)`, `VaultError::BlobTooLarge`.
  - `pub struct BlobWriter<W: Write>`: `encrypted(out: W, subkeys: &Subkeys, archive_id: &ArchiveId) -> io::Result<Self>` (writes the header at once), `impl Write`, `finish(self) -> io::Result<W>`.
  - `pub struct BlobReader<R: Read>`: `encrypted(input: R, subkeys: &Subkeys, archive_id: &ArchiveId) -> io::Result<Self>` (reads and checks the header at once), `impl Read`.
  - Task 3 adds `plaintext` constructors to both; keep the inner representation an enum so it fits.

Behaviour the code must have:

- `ChunkSealer` buffers input in a `Zeroizing<Vec<u8>>`; every time it holds 65536 bytes it writes `encrypt_next`. `finish` writes `encrypt_last` of the remainder (possibly empty), flushes, returns `W`. AEAD failure maps to `BlobTooLarge`.
- `ChunkOpener` reads up to 65552 bytes (loop until full or EOF):
  - 65552 bytes: `decrypt_next`.
  - 16..65551 bytes: `decrypt_last`, then one more read must return 0, else `BlobCorrupted`.
  - 0 bytes (header only, or right after a full chunk): `BlobTruncated`.
  - 1..15 bytes: `BlobCorrupted`.
  - Any tag failure: `BlobCorrupted`. After the last chunk it returns 0 forever.
  - Decrypted plaintext held in `Zeroizing<Vec<u8>>`.
- Header parse: fewer than 24 bytes: `BlobTruncated`; magic not `MSBE`: `BlobCorrupted`; version byte not 1: `UnsupportedBlobVersion(v)`.
- `BlobReader::read`: when the zstd decoder returns 0 for a non-empty `buf`, drain the opener and require that its last chunk was verified (`BlobTruncated` otherwise) before returning 0.

- [ ] **Step 1: Write the tests** in `tests/blob_stream.rs`. Helpers: `known_subkeys()`, `known_archive_id()` (as `tests/subkeys.rs`), `noise(len: usize, seed: u64) -> Vec<u8>` (xorshift64, incompressible), `seal(message: &[u8]) -> Vec<u8>`, `open(file: &[u8]) -> io::Result<Vec<u8>>` (`read_to_end`), `vault_error(err: &io::Error) -> &VaultError` (`err.get_ref().unwrap().downcast_ref().unwrap()`).

| Test | Input | Assertion |
|---|---|---|
| `empty_message_round_trips` | `b""` | `open(seal) == b""`; `file[..5] == b"MSBE\x01"`; `file.len() == 24 + zstd::encode_all(&b""[..], 3).len() + 16` |
| `single_chunk_round_trips` | 1000 bytes noise | round-trip equal, `file.len() < 24 + 65552` |
| `multi_chunk_round_trips` | 300 000 bytes noise | round-trip equal, `file.len() > 24 + 4 * 65552` |
| `exact_chunk_multiple_round_trips_and_ends_with_empty_last_chunk` | find noise length whose zstd frame is exactly 131072 bytes (search lengths near 131072 with `zstd::encode_all`, level 3) | round-trip equal; `file.len() == 24 + 2 * 65552 + 16` |
| `file_decrypts_with_reference_stream_construction` | 1000 bytes | decrypt with `DecryptorBE32::<XChaCha20Poly1305>` directly, nonce prefix `file[5..24]`, AD `b"mailstore-blob/v1/"` + archive id, then `zstd::decode_all` equals input (pins the layout independently) |
| `bit_flip_is_rejected` | multi-chunk; flip one bit at offset `24 + 100` | `BlobCorrupted` |
| `chunk_reorder_is_rejected` | multi-chunk; swap the first two 65552-byte chunks | `BlobCorrupted` |
| `truncated_after_full_chunk_is_rejected` | the exact-multiple file from above, cut to `24 + 2 * 65552`; also a multi-chunk file cut to `24 + 65552` | `BlobTruncated` |
| `truncated_inside_last_chunk_is_rejected` | single chunk, drop last byte | `BlobCorrupted` |
| `trailing_bytes_are_rejected` | single chunk + `[0]` | `BlobCorrupted` |
| `short_header_is_truncated` | `b""` and `b"MSBE\x01"` | `BlobTruncated` at `BlobReader::encrypted` |
| `bad_magic_is_rejected` | `file[0] = b'X'` | `BlobCorrupted` |
| `unknown_version_is_rejected` | `file[4] = 2` | `UnsupportedBlobVersion(2)` |
| `wrong_key_is_rejected` | open with subkeys of another DEK | `BlobCorrupted` |
| `wrong_archive_id_is_rejected` | open with another archive id | `BlobCorrupted` |
| `writer_dropped_without_finish_reads_as_truncated` | write 1000 bytes into `BlobWriter::encrypted(&mut vec, …)`, drop it | `BlobTruncated` |
| `two_seals_of_same_message_differ` | same input twice | files differ (random nonce prefix) |

- [ ] **Step 2: Implement** the five modules and error variants per the Interfaces block. `ChunkSealer`/`ChunkOpener` are `pub(crate)`.
- [ ] **Step 3: Run** `cargo test -p mailstore-vault --test blob_stream`. Expected: all pass.
- [ ] **Step 4: Commit** `feat(vault): add encrypted blob streams over zstd and STREAM BE32`.

---

### Task 3: Plaintext mode, 100 MB round-trip, format spec

**Files:**
- Modify: `crates/mailstore-vault/src/blob_writer.rs`, `src/blob_reader.rs` (plaintext constructors)
- Create: `docs/architecture/blob-format.md`
- Modify: `CLAUDE.md` (one bullet under "Where the rest lives": `- **Blob format**: docs/architecture/blob-format.md.`)
- Modify: `cspell-words.txt` (new words only, if `cspell` flags any: e.g. `MSBE`, `zstd`, `xorshift`)
- Test: `crates/mailstore-vault/tests/blob_stream.rs` (append), new `crates/mailstore-vault/tests/blob_large.rs`

**Interfaces:**
- Consumes: Task 2 types.
- Produces: `BlobWriter::plaintext(out: W) -> io::Result<Self>`, `BlobReader::plaintext(input: R) -> io::Result<Self>`.

- [ ] **Step 1: Write the tests.**
  - `plaintext_round_trips_and_is_bare_zstd` (in `blob_stream.rs`): 300 000 bytes noise; `zstd::decode_all(&file[..]) == input`; `BlobReader::plaintext` round-trips; `file[..4]` is the zstd magic `28 b5 2f fd`.
  - `hundred_megabyte_message_round_trips` (in `blob_large.rs`): stream 100 × 1 048 576 bytes of noise (1 MiB pieces, distinct seeds) into `BlobWriter::encrypted` over a `Vec<u8>`, hashing each piece with SHA-256 as it is written; read back with `BlobReader` in 1 MiB reads, hashing; assert equal digests and total length `104_857_600`. Never hold the input as one buffer.
- [ ] **Step 2: Implement** the plaintext variants (zstd level 3 encoder straight over `W`; decoder straight over `R`).
- [ ] **Step 3: Write `docs/architecture/blob-format.md`**, same audience and tone as `docs/architecture/vault-format.md`: purpose; encrypted layout (header table, chunk rule, empty last chunk, AD bytes); plaintext layout; names; reader errors and when each fires; "output is untrusted until the reader returns end of stream"; what is not wiped (zstd internal buffers, tracked by MAIL-55); name-to-content check belongs to the store (MAIL-28); versioning (independent version byte; any change to layout, chunk size, AD or compression needs a new one); tests that pin the format (`tests/blob_name.rs`, `file_decrypts_with_reference_stream_construction`).
- [ ] **Step 4: Run** `cargo test -p mailstore-vault --test blob_stream --test blob_large`. Expected: all pass; note the 100 MB test duration in the report.
- [ ] **Step 5: Commit** `feat(vault): add plaintext blob mode and document the blob format`.
