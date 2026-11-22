# MAIL-20 Vault Header and Key Slots Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mailstore-vault` can create, serialize, parse and unlock a `vault.json` v1 header: random DEK, HKDF subkeys, Argon2id password slot, recovery code slot, password change by re-wrap.

**Architecture:** Pure library code, no file I/O and no Tauri. A `VaultHeader` is parsed from bytes with strict validation (format, version, KDF bounds) before any key derivation runs. Each slot wraps the DEK with XChaCha20-Poly1305 under a KEK derived from the slot secret; the AEAD associated data binds format version, archive id, slot kind, salt and KDF params, so any header tamper fails the unwrap. Key material lives in `secrecy::SecretBox` / `zeroize::Zeroizing`.

**Tech Stack:** Rust 1.99.1, RustCrypto `chacha20poly1305` (XChaCha20Poly1305), `argon2`, `hkdf`, `sha2`, `base16ct`, `base64ct`; `secrecy`, `zeroize`, `getrandom`, `serde`/`serde_json`, `thiserror`, `unicode-normalization`.

**Spec:** `docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md` §6.1, §6.2; task MAIL-20 (description lists scope decisions).

## Global Constraints

- RustCrypto primitives only, no custom cryptography. Add every dependency with `cargo add -p mailstore-vault <crate>` so the latest stable version is pinned; adapt to that version's API.
- DEK: 256-bit random, generated once per archive. Subkeys via HKDF-SHA256 from the DEK: `db-key`, `blob-key`, `blob-name-key`.
- Password slot: KEK = Argon2id(password, 16-byte salt); default m=64 MiB, t=3, p=1, calibrated at creation to about 1 s; params stored in the slot and bounded on read.
- Recovery slot: 128-bit recovery code shown once at creation (printable).
- Password change re-wraps the DEK only.
- Out of scope: device slot (MAIL-24), lock state (MAIL-22), `.lock` (MAIL-23), reading/writing `vault.json` on disk, UI.
- Clean code (`docs/architecture/clean-code.md`): file ≤180 lines (no blanks/comments), function ≤40 lines, complexity ≤10, params ≤4, no `unwrap`/`expect` outside tests, no code comments anywhere (tests included), no doc comments (internal crate), English names.
- Test names describe behaviour, e.g. `unlock_with_wrong_password_returns_invalid_credentials`.
- Per task: run `cargo test -p mailstore-vault` and `cargo guard` once at the end; never the full workspace suite (CI is the integration gate).
- New technical words go in `cspell-words.txt` (sorted, lowercase): expected at least `argon`, `xchacha`, `zeroize`, `zeroizing`, `kib`, `nfc`, `nfd`, `ikm`, `base16ct`, `base64ct` as they appear.

## Review Focus

- Header written by a newer app (`"version": 2`, unknown fields): `from_json` returns `UnsupportedVersion(2)`, not `MalformedHeader`. Test in Task 3.
- Hostile header with `memory_kib` 4 GiB or `iterations` 0: rejected by `from_json` with `KdfParamsOutOfBounds` before any Argon2 run. Test in Task 3.
- Recovery code typed by a person in lowercase, with spaces or without dashes: accepted; wrong length or non-hex: `MalformedRecoveryCode`. Test in Task 2.
- Password typed on iOS (NFD) and on Windows (NFC): both unlock the same vault, because passwords are NFC-normalized before Argon2id. Test in Task 4.
- Password slot copied from archive A into archive B's header: `InvalidCredentials`, because the archive id is in the associated data. Test in Task 4.

---

### Task 1: Crate setup, errors, archive id, DEK and HKDF subkeys

**Files:**
- Modify: `crates/mailstore-vault/Cargo.toml`, `Cargo.toml` (root), `crates/mailstore-vault/src/lib.rs`, `cspell-words.txt`
- Create: `crates/mailstore-vault/src/error.rs`, `src/random.rs`, `src/archive_id.rs`, `src/keys.rs`
- Test: `crates/mailstore-vault/tests/subkeys.rs`

**Interfaces:**
- Produces:
  - `pub enum VaultError` (thiserror): `MalformedHeader(String)`, `UnsupportedVersion(u32)`, `KdfParamsOutOfBounds`, `InvalidCredentials`, `NotEncrypted`, `MalformedRecoveryCode`, `EmptyPassword`, `RandomUnavailable`, `KeyDerivation`. Messages: lowercase, no trailing period, e.g. `"wrong credential or tampered vault header"` for `InvalidCredentials`.
  - `pub(crate) fn random_bytes<const N: usize>() -> Result<[u8; N], VaultError>` (getrandom; failure maps to `RandomUnavailable`).
  - `pub struct ArchiveId([u8; 16])`, `Clone, Copy, Debug, PartialEq, Eq`; `generate() -> Result<Self, VaultError>`, `from_bytes([u8; 16]) -> Self`, `as_bytes(&self) -> &[u8; 16]`, `to_hex(&self) -> String` (lowercase, `base16ct`), `from_hex(&str) -> Result<Self, VaultError>` (`MalformedHeader` on error). Serde: serializes as the hex string.
  - `pub struct Dek(SecretBox<[u8; 32]>)`: `generate() -> Result<Self, VaultError>`, `from_bytes([u8; 32]) -> Self`, `pub(crate) fn expose(&self) -> &[u8; 32]`. No `Debug` that prints bytes, no `Clone`.
  - `pub struct Subkeys` with `db_key()`, `blob_key()`, `blob_name_key()`, each `-> &SecretBox<[u8; 32]>`.
  - `pub fn derive_subkeys(dek: &Dek, archive_id: &ArchiveId) -> Result<Subkeys, VaultError>`: HKDF-SHA256, salt = archive id bytes, IKM = DEK, info = `mailstore/v1/db-key`, `mailstore/v1/blob-key`, `mailstore/v1/blob-name-key`, 32 bytes each; expand failure maps to `KeyDerivation`.
  - `lib.rs` re-exports every `pub` item of every module (`pub use`), modules private.

- [ ] **Step 1: Add dependencies** — `cargo add -p mailstore-vault chacha20poly1305 argon2 hkdf sha2 base16ct base64ct secrecy zeroize getrandom thiserror serde serde_json unicode-normalization` with `serde/derive`, `base16ct/alloc`, `base64ct/alloc`, `zeroize/derive`. Add to the root `Cargo.toml` so tests are fast in debug builds:

```toml
[profile.dev.package.argon2]
opt-level = 3

[profile.dev.package.blake2]
opt-level = 3
```

- [ ] **Step 2: Write the failing test** in `tests/subkeys.rs`. The expected values were computed independently with Python stdlib HMAC-SHA256 (RFC 5869).

```rust
fn known_dek() -> Dek { Dek::from_bytes(core::array::from_fn(|index| index as u8)) }
fn known_archive_id() -> ArchiveId { ArchiveId::from_hex("a0a1a2a3a4a5a6a7a8a9aaabacadaeaf").unwrap() }

#[test]
fn derive_subkeys_matches_independent_hkdf_vectors() {
    let subkeys = derive_subkeys(&known_dek(), &known_archive_id()).unwrap();
    assert_eq!(hex(subkeys.db_key()), "4c423ca2e47dd46168079b22467ef0131f4146b7f4b5d84723af01462313c60f");
    assert_eq!(hex(subkeys.blob_key()), "1234302c749cd008b7c9ef7f0ed0efe5c53261378a4d0ff770eb581415c3b8b8");
    assert_eq!(hex(subkeys.blob_name_key()), "856ccd1cf7edf43020a2164912650a0595ad3929e583ea71ca20d040a39e5bb0");
}
```

Also: `derive_subkeys_differs_per_archive_id`, `archive_id_hex_round_trips`, `archive_id_from_hex_rejects_wrong_length` (31 hex chars gives `MalformedHeader`), `generated_deks_differ` (compare derived `db_key` of two generated DEKs).

- [ ] **Step 3: Run** `cargo test -p mailstore-vault --test subkeys` — expected FAIL (items not defined).
- [ ] **Step 4: Implement** the Produces items in the listed files.
- [ ] **Step 5: Run** `cargo test -p mailstore-vault` and `cargo guard` — expected PASS.
- [ ] **Step 6: Commit** — `feat(vault): add DEK, archive id and HKDF subkeys`.

### Task 2: Argon2id parameters, calibration and recovery code

**Files:**
- Create: `crates/mailstore-vault/src/kdf.rs`, `crates/mailstore-vault/src/recovery.rs`
- Modify: `crates/mailstore-vault/src/lib.rs`
- Test: `crates/mailstore-vault/tests/kdf_params.rs`, `crates/mailstore-vault/tests/recovery_code.rs`, unit test module in `recovery.rs` for the `pub(crate)` KEK

**Interfaces:**
- Consumes: `VaultError`, `random_bytes` (Task 1).
- Produces:
  - `pub struct Argon2idParams { pub memory_kib: u32, pub iterations: u32, pub parallelism: u32 }`, `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `Argon2idParams::DEFAULT` = `{ memory_kib: 65_536, iterations: 3, parallelism: 1 }`.
  - `pub fn validate(&self) -> Result<(), VaultError>`: bounds `memory_kib` 19_456..=1_048_576, `iterations` 1..=16, `parallelism` 1..=4; else `KdfParamsOutOfBounds`.
  - `pub fn calibrate(default_elapsed: Duration) -> Argon2idParams`: target 1 s; `iterations = clamp(ceil(3 × 1000 ms / elapsed_ms), 3, 12)`, zero elapsed gives 12; memory and parallelism stay default.
  - `pub fn measure_default_cost() -> Result<Duration, VaultError>`: one `derive_password_kek` with `DEFAULT` on a fixed dummy password and zero salt, timed with `Instant`.
  - `pub(crate) fn derive_password_kek(password: &SecretString, salt: &[u8; 16], params: &Argon2idParams) -> Result<SecretBox<[u8; 32]>, VaultError>`: validates params first; NFC-normalizes the password (`unicode-normalization`) into a `Zeroizing<String>`; `Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(m, t, p, Some(32)))`, `hash_password_into`; errors map to `KeyDerivation`.
  - `pub struct RecoveryCode(SecretBox<[u8; 16]>)`: `pub(crate) fn generate() -> Result<Self, VaultError>`, `pub fn parse(text: &str) -> Result<Self, VaultError>`, `pub fn to_printable(&self) -> SecretString`.
  - Printable form: 32 uppercase hex digits in 8 groups of 4 joined by `-`, e.g. `0011-2233-4455-6677-8899-AABB-CCDD-EEFF`. `parse` drops ASCII whitespace and `-`, accepts either case, requires exactly 32 hex digits, else `MalformedRecoveryCode`. Intermediate strings in `Zeroizing`.
  - `pub(crate) fn derive_recovery_kek(code: &RecoveryCode, salt: &[u8; 16]) -> Result<SecretBox<[u8; 32]>, VaultError>`: HKDF-SHA256, salt = slot salt, IKM = code bytes, info = `mailstore/v1/recovery-kek`.

- [ ] **Step 1: Write the failing tests.**

`tests/kdf_params.rs`:
```rust
#[test]
fn calibrate_scales_iterations_to_one_second() {
    assert_eq!(calibrate(Duration::from_millis(500)).iterations, 6);
    assert_eq!(calibrate(Duration::from_millis(1000)).iterations, 3);
}
#[test]
fn calibrate_never_goes_below_default_iterations() { assert_eq!(calibrate(Duration::from_millis(2000)).iterations, 3); }
#[test]
fn calibrate_caps_iterations_on_fast_devices() {
    assert_eq!(calibrate(Duration::from_millis(100)).iterations, 12);
    assert_eq!(calibrate(Duration::ZERO).iterations, 12);
}
#[test]
fn calibrate_keeps_default_memory_and_parallelism() { /* memory_kib 65_536, parallelism 1 */ }
#[test]
fn validate_accepts_default_and_bounds() { /* DEFAULT, {19_456,1,1}, {1_048_576,16,4} are Ok */ }
#[test]
fn validate_rejects_out_of_bounds_params() { /* memory 19_455, memory 1_048_577, iterations 0, iterations 17, parallelism 0, parallelism 5 → KdfParamsOutOfBounds */ }
```

`tests/recovery_code.rs`: `printable_code_has_eight_groups_of_four_uppercase_hex` (parse `"00112233445566778899aabbccddeeff"`, `to_printable` exposes `"0011-2233-4455-6677-8899-AABB-CCDD-EEFF"`), `parse_accepts_lowercase_spaces_and_missing_dashes` (`"0011 2233-4455 6677 8899aabb ccdd-eeff"` prints the same), `parse_rejects_wrong_length` (31 and 33 digits), `parse_rejects_non_hex` (`"G011-…"`).

Unit test in `recovery.rs` (independent Python HKDF vector):
```rust
#[test]
fn recovery_kek_matches_independent_hkdf_vector() {
    let code = RecoveryCode::parse("00112233445566778899aabbccddeeff").unwrap();
    let salt: [u8; 16] = core::array::from_fn(|index| 0xb0 + index as u8);
    let kek = derive_recovery_kek(&code, &salt).unwrap();
    assert_eq!(hex(&kek), "b9554edc2d7209decfbfa585a1947e6f1b8175e361cbfc5633b2742ece741bac");
}
```

Unit tests in `kdf.rs`: `password_kek_is_deterministic_for_same_salt`, `password_kek_differs_per_salt`, `nfc_and_nfd_passwords_derive_the_same_kek` (`"caf\u{e9}"` vs `"cafe\u{301}"`), `derive_rejects_out_of_bounds_params_before_hashing`. Use `{19_456, 1, 1}` in every test that hashes.

- [ ] **Step 2: Run** `cargo test -p mailstore-vault` — expected FAIL (items not defined).
- [ ] **Step 3: Implement** the Produces items.
- [ ] **Step 4: Run** `cargo test -p mailstore-vault` and `cargo guard` — expected PASS.
- [ ] **Step 5: Commit** — `feat(vault): add Argon2id params with calibration and recovery code`.

### Task 3: Key slots and `vault.json` model

**Files:**
- Create: `crates/mailstore-vault/src/encoding.rs`, `src/slot.rs`, `src/header.rs`
- Modify: `crates/mailstore-vault/src/lib.rs`
- Test: `crates/mailstore-vault/tests/header_format.rs`, unit tests in `slot.rs`

**Interfaces:**
- Consumes: Task 1 and Task 2 items.
- Produces:
  - `encoding.rs`: serde `with` modules for `[u8; 16]`, `[u8; 24]`, `[u8; 48]` as standard padded base64 (`base64ct::Base64`); wrong length → serde error.
  - `pub enum SlotKind { Password, Recovery }`.
  - `pub enum KeySlot` (serde `tag = "kind"`, `rename_all = "snake_case"`, `deny_unknown_fields` on variants):
    - `Password { argon2id: Argon2idParams, salt: [u8; 16], nonce: [u8; 24], wrapped_dek: [u8; 48] }`
    - `Recovery { salt: [u8; 16], nonce: [u8; 24], wrapped_dek: [u8; 48] }`
  - `pub(crate) fn seal_password_slot(dek: &Dek, archive_id: &ArchiveId, password: &SecretString, params: Argon2idParams) -> Result<KeySlot, VaultError>` and `pub(crate) fn seal_recovery_slot(dek: &Dek, archive_id: &ArchiveId, code: &RecoveryCode) -> Result<KeySlot, VaultError>`: fresh random salt and nonce each call.
  - `pub(crate) fn open_password_slot(slot: &KeySlot, archive_id: &ArchiveId, password: &SecretString) -> Result<Dek, VaultError>` and `open_recovery_slot(slot, archive_id, code)`: AEAD failure → `InvalidCredentials`.
  - Associated data, exact byte layout: `b"mailstore-vault/v1/"` ‖ kind (`b"password"` or `b"recovery"`) ‖ `0x00` ‖ archive id (16) ‖ salt (16) ‖ for password only `memory_kib`, `iterations`, `parallelism` as u32 little-endian.
  - `pub const FORMAT_NAME: &str = "mailstore-vault"`, `pub const FORMAT_VERSION: u32 = 1`.
  - `pub enum VaultMode { Encrypted, Plaintext }` (serde snake_case).
  - `pub struct VaultHeader { archive_id, mode, slots: Vec<KeySlot> }` (fields private; `format` and `version` written on serialize): `pub fn from_json(bytes: &[u8]) -> Result<Self, VaultError>`, `pub fn to_json(&self) -> Result<Vec<u8>, VaultError>` (pretty, trailing newline), `pub fn archive_id(&self) -> &ArchiveId`, `pub fn mode(&self) -> VaultMode`, `pub(crate) fn new(archive_id, mode, slots) -> Self`, `pub(crate) fn password_slot(&self) -> Option<&KeySlot>`, `pub(crate) fn recovery_slot(&self) -> Option<&KeySlot>`, `pub(crate) fn replace_password_slot(&mut self, slot: KeySlot)`.
  - `from_json` order: (1) parse a probe `{ format: String, version: u32 }` ignoring other fields; wrong `format` → `MalformedHeader`; `version != 1` → `UnsupportedVersion(version)`; (2) full parse with `deny_unknown_fields` → serde errors as `MalformedHeader(message)`; (3) validate: plaintext needs zero slots, encrypted needs exactly one password slot and at most one recovery slot (else `MalformedHeader`); every password slot's `argon2id.validate()`.

JSON shape (document it verbatim in Task 4):
```json
{
  "format": "mailstore-vault",
  "version": 1,
  "archive_id": "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf",
  "mode": "encrypted",
  "slots": [
    { "kind": "password", "argon2id": { "memory_kib": 65536, "iterations": 3, "parallelism": 1 },
      "salt": "<base64, 16 bytes>", "nonce": "<base64, 24 bytes>", "wrapped_dek": "<base64, 48 bytes>" },
    { "kind": "recovery", "salt": "…", "nonce": "…", "wrapped_dek": "…" }
  ]
}
```

- [ ] **Step 1: Write the failing tests.**

Unit tests in `slot.rs` (Argon2 params `{19_456, 1, 1}`): `password_slot_round_trips_dek`, `recovery_slot_round_trips_dek`, `open_with_wrong_password_returns_invalid_credentials`, `open_with_other_archive_id_returns_invalid_credentials`, `open_with_changed_params_returns_invalid_credentials`, `open_with_flipped_wrapped_byte_returns_invalid_credentials`, `sealing_twice_uses_fresh_salt_and_nonce`. Compare DEKs through `expose()`.

`tests/header_format.rs` works on JSON text built with `serde_json::json!` and valid base64 of the right lengths (helper `encrypted_header_json(params_value)`):
```rust
#[test]
fn from_json_rejects_newer_version_with_unknown_fields() {
    let bytes = br#"{"format":"mailstore-vault","version":2,"future":true}"#;
    assert!(matches!(VaultHeader::from_json(bytes), Err(VaultError::UnsupportedVersion(2))));
}
#[test]
fn from_json_rejects_huge_memory_before_hashing() {
    let bytes = encrypted_header_json(json!({"memory_kib": 4_194_304, "iterations": 3, "parallelism": 1}));
    assert!(matches!(VaultHeader::from_json(&bytes), Err(VaultError::KdfParamsOutOfBounds)));
}
```
Also: `from_json_rejects_zero_iterations`, `from_json_rejects_foreign_format_name`, `from_json_rejects_invalid_json` (`MalformedHeader`), `from_json_rejects_wrong_salt_length`, `from_json_rejects_missing_password_slot`, `from_json_rejects_two_password_slots`, `from_json_rejects_plaintext_with_slots`, `from_json_rejects_unknown_slot_kind`, `to_json_then_from_json_round_trips` (archive id, mode, `to_json` bytes equal after a second round trip).

- [ ] **Step 2: Run** `cargo test -p mailstore-vault` — expected FAIL.
- [ ] **Step 3: Implement** the Produces items.
- [ ] **Step 4: Run** `cargo test -p mailstore-vault` and `cargo guard` — expected PASS.
- [ ] **Step 5: Commit** — `feat(vault): add key slots and vault.json v1 model`.

### Task 4: Vault API, known-answer vectors and format document

**Files:**
- Create: `crates/mailstore-vault/src/vault.rs`, `crates/mailstore-vault/tests/vault_unlock.rs`, `crates/mailstore-vault/tests/known_answers.rs`, `crates/mailstore-vault/tests/vectors/vault-v1.json`, `crates/mailstore-vault/tests/vectors/vault-v1-expected.json`, `docs/architecture/vault-format.md`
- Modify: `crates/mailstore-vault/src/lib.rs`, `cspell-words.txt`, `CLAUDE.md` only if it indexes `docs/architecture/` files

**Interfaces:**
- Consumes: everything above.
- Produces:
  - `pub enum Credential<'a> { Password(&'a SecretString), RecoveryCode(&'a RecoveryCode) }`.
  - `pub struct CreatedVault { pub header: VaultHeader, pub dek: Dek, pub recovery_code: RecoveryCode }`.
  - `pub fn create_encrypted_vault(password: &SecretString, params: Argon2idParams) -> Result<CreatedVault, VaultError>`: empty password string → `EmptyPassword` (whitespace-only passwords are allowed); `params.validate()`; fresh archive id, DEK, recovery code; one password slot then one recovery slot.
  - `pub fn create_plaintext_vault() -> Result<VaultHeader, VaultError>`.
  - `impl VaultHeader { pub fn unlock(&self, credential: Credential<'_>) -> Result<Dek, VaultError>; pub fn change_password(&mut self, current: Credential<'_>, new_password: &SecretString, params: Argon2idParams) -> Result<(), VaultError> }`. Plaintext mode → `NotEncrypted`. Missing recovery slot with a recovery credential → `InvalidCredentials`. `change_password` unlocks with `current` (so a forgotten password is reset with the recovery code), rejects an empty new password, re-seals only the password slot; the recovery slot and the DEK stay unchanged.

- [ ] **Step 1: Write the failing tests** in `tests/vault_unlock.rs`, params `{19_456, 1, 1}`, "data readable" = a value sealed with `blob_key` before the change opens after it (XChaCha20-Poly1305 from the test with a fixed nonce).

```rust
#[test]
fn unlock_with_wrong_password_returns_invalid_credentials() { … }
#[test]
fn unlock_with_recovery_code_returns_same_subkeys_as_password() { … }
#[test]
fn password_change_keeps_data_readable() {
    let mut created = create_encrypted_vault(&secret("old pass"), TEST_PARAMS).unwrap();
    let blob_key = derive_subkeys(&created.dek, created.header.archive_id()).unwrap();
    let ciphertext = seal_sample(blob_key.blob_key(), b"message body");
    created.header.change_password(Credential::Password(&secret("old pass")), &secret("new pass"), TEST_PARAMS).unwrap();
    let reparsed = VaultHeader::from_json(&created.header.to_json().unwrap()).unwrap();
    let dek = reparsed.unlock(Credential::Password(&secret("new pass"))).unwrap();
    let subkeys = derive_subkeys(&dek, reparsed.archive_id()).unwrap();
    assert_eq!(open_sample(subkeys.blob_key(), &ciphertext), b"message body");
    assert!(matches!(reparsed.unlock(Credential::Password(&secret("old pass"))), Err(VaultError::InvalidCredentials)));
}
```
Also: `password_change_with_recovery_code_resets_forgotten_password`, `password_change_keeps_recovery_code_valid`, `tampered_archive_id_returns_invalid_credentials` (edit `archive_id` in the JSON text, then `from_json` + `unlock`), `tampered_iterations_returns_invalid_credentials` (1 → 2, still in bounds), `password_slot_from_other_archive_returns_invalid_credentials` (splice slot JSON of vault A into vault B), `unlock_plaintext_vault_returns_not_encrypted`, `create_with_empty_password_returns_empty_password`, `create_with_out_of_bounds_params_returns_kdf_params_out_of_bounds`, `nfd_password_unlocks_vault_created_with_nfc`, `printed_recovery_code_parses_back_and_unlocks`.

- [ ] **Step 2: Run** `cargo test -p mailstore-vault --test vault_unlock` — expected FAIL.
- [ ] **Step 3: Implement** `vault.rs`.
- [ ] **Step 4: Run** `cargo test -p mailstore-vault --test vault_unlock` — expected PASS.
- [ ] **Step 5: Generate the regression vectors once.** A throwaway program in `.tmp/` (not committed) calls `create_encrypted_vault` with password `"correct horse battery staple"` and params `{19_456, 2, 1}`, writes `header.to_json()` to `tests/vectors/vault-v1.json`, and writes `vault-v1-expected.json` = `{ "password", "recovery_code" (printable), "db_key", "blob_key", "blob_name_key" (lowercase hex) }`. These are regression vectors pinning the format; primitive correctness is covered by RustCrypto's own test vectors and by the independent HKDF vectors of Tasks 1–2.
- [ ] **Step 6: Write** `tests/known_answers.rs`: `committed_vector_unlocks_with_password_to_expected_subkeys`, `committed_vector_unlocks_with_recovery_code_to_expected_subkeys`, `committed_vector_reserializes_byte_identical` (`to_json(from_json(file)) == file`). Read files with `include_bytes!` / `include_str!`.
- [ ] **Step 7: Write** `docs/architecture/vault-format.md`: purpose, JSON shape (Task 3 block), field table with types and sizes, `from_json` validation order and bounds, DEK and subkey derivation (HKDF salt and info strings), password KEK (Argon2id v0x13, NFC, defaults, calibration rule), recovery code (format, parse tolerance, HKDF info), AEAD and the exact associated-data layout, password change semantics, what is never stored (device slot, plaintext keys), versioning rule (unknown version refused), test vector location. Plain English, no marketing.
- [ ] **Step 8: Run** `cargo test -p mailstore-vault`, `cargo guard`, `pnpm spell` — expected PASS.
- [ ] **Step 9: Commit** — `feat(vault): add vault create, unlock and password change with test vectors`.

### Integration (controller, not a subagent task)

- [ ] Push `feat/mail-20-vault-key-slots`, open the PR; CI (windows, ubuntu, macos) is the gate. Fix rounds on red.
- [ ] Fast-forward merge to `main`, confirm CI green on `main`, tick the MAIL-20 DoD, task to `done`.
