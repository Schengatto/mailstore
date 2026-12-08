# Vault format

Version 1 of `vault.json`, the header of the encrypted portable mail archive. It is
implemented by the `mailstore-vault` crate. This document is for a developer who writes a
second reader of the format or audits this one. Where this text and the code disagree, the
code in `crates/mailstore-vault/src/` is the source of truth; report the difference.

## Purpose

`vault.json` sits at the root of an archive. It holds no mail and no plaintext key. It
holds the archive id, the mode (encrypted or plaintext) and, in encrypted mode, key slots.
Each slot stores the data encryption key (DEK) wrapped under a key derived from one
secret: the user password or the recovery code. Any one slot unlocks the same DEK.

The DEK never changes after creation. Changing the password re-wraps the DEK in a new
password slot, so the archive data is not re-encrypted.

## JSON shape

```json
{
  "format": "mailstore-vault",
  "version": 1,
  "archive_id": "19bfa45321555fd39917186964f7a84d",
  "mode": "encrypted",
  "slots": [
    {
      "kind": "password",
      "argon2id": {
        "memory_kib": 19456,
        "iterations": 2,
        "parallelism": 1
      },
      "salt": "y0Ex/uCJmSDYK0kCYAEIng==",
      "nonce": "350hoVitRWSQQkxze4cK5beyUeygAUIw",
      "wrapped_dek": "JHMwsFjx4SEXaVKVxu/B+q4524iike5Hnz82dgBu9BzS1VIHnSYT7jP3yjgGeRPF"
    },
    {
      "kind": "recovery",
      "salt": "6Om7j8GeuT/gJNIRNREu5Q==",
      "nonce": "9T7NcFfVshuTnd/wsrl72vgJAr437ZfV",
      "wrapped_dek": "dKvC87EOQgkGzpBQx4fiSO7LgMGc8BDc5XQaofYGe3BlA8+0XXQDyZhcHtDjSPvL"
    }
  ]
}
```

A plaintext vault has `"mode": "plaintext"` and `"slots": []`.

The writer emits pretty-printed JSON with two-space indentation and a trailing newline.
Parsing and writing the same header gives identical bytes; the committed vector checks
this.

## Fields

| Field | Type | Size or range | Notes |
|---|---|---|---|
| `format` | string | exactly `mailstore-vault` | Any other value is rejected. |
| `version` | integer | exactly `1` | Any other value is refused. |
| `archive_id` | string | 32 hex characters, 16 bytes | Written lowercase, read in either case. Random per archive. |
| `mode` | string | `encrypted` or `plaintext` | |
| `slots` | array | see below | Empty in plaintext mode. |
| `kind` | string | `password` or `recovery` | Selects the slot variant. |
| `argon2id.memory_kib` | integer | 19456 to 262144 | Password slot only. |
| `argon2id.iterations` | integer | 1 to 16 | Password slot only. |
| `argon2id.parallelism` | integer | 1 to 4 | Password slot only. |
| `salt` | string | base64, 16 bytes | Random per slot and per seal. |
| `nonce` | string | base64, 24 bytes | Random per slot and per seal. |
| `wrapped_dek` | string | base64, 48 bytes | 32 bytes of DEK plus a 16-byte authentication tag. |

Base64 is the standard alphabet with padding. A value that decodes to another length is
rejected. Unknown keys are rejected in the document, in slots and in the Argon2id object.

## Validation order

`VaultHeader::from_json` runs these checks in order and stops at the first failure. No key
derivation runs before all of them pass.

1. The bytes must be JSON with a string `format` and an integer `version`. Otherwise
   `MalformedHeader`.
2. `format` must equal `mailstore-vault`. Otherwise `MalformedHeader`.
3. `version` must equal `1`. Otherwise `UnsupportedVersion(version)`. This check runs
   before the full parse, so a future version with different fields is reported as
   unsupported and not as malformed.
4. The full document is parsed with unknown keys denied, base64 lengths enforced and the
   archive id decoded. Otherwise `MalformedHeader`.
5. Plaintext mode must have no slots. Otherwise `MalformedHeader`.
6. Encrypted mode must have exactly one password slot and at most one recovery slot.
   Otherwise `MalformedHeader`.
7. Every password slot must have Argon2id parameters inside the bounds above. Otherwise
   `KdfParamsOutOfBounds`. The bounds stop a tampered header from forcing a huge memory
   allocation.

## Data encryption key and subkeys

The DEK is 32 random bytes from the operating system random source. The archive never uses
it directly. Three subkeys come from HKDF-SHA256 with the DEK as input key material and the
16 raw bytes of `archive_id` as salt. Each subkey is 32 bytes and has its own `info`
string, in ASCII:

| Subkey | `info` |
|---|---|
| database key | `mailstore/v1/db-key` |
| blob key | `mailstore/v1/blob-key` |
| blob name key | `mailstore/v1/blob-name-key` |

## Password key

The password key encryption key (KEK) comes from Argon2id, version 0x13, with the
parameters stored in the slot, the slot `salt` and a 32-byte output.

- The password is normalized to Unicode NFC and encoded as UTF-8 before hashing, so the
  composed and decomposed spellings of the same text unlock the same slot.
- The password must not be empty. A password of only whitespace is allowed.
- Creation defaults are 65536 KiB, 3 iterations, 1 lane. Calibration keeps memory and
  parallelism at the defaults and sets `iterations = ceil(3 * 1000 / elapsed_ms)`, where
  `elapsed_ms` is the time one default derivation took on the device, clamped to 3 to 12.
  An elapsed time of 0 ms gives 12. The target is about one second per unlock.
- Calibration only chooses the value written at creation or password change. A reader
  always uses the values stored in the slot.

## Recovery code

The recovery code is 16 random bytes. It is shown to the user once, as 32 uppercase
hexadecimal digits in 8 groups of 4 separated by dashes, for example
`1962-0139-3D33-A14E-6266-BC64-2147-E6E9`.

When parsing, every ASCII whitespace character and every dash is ignored, and the
remaining text is read as hexadecimal in either case. It must decode to exactly 16 bytes.
Otherwise the error is `MalformedRecoveryCode`.

The code has full entropy, so it needs no password hashing. The recovery KEK is
HKDF-SHA256 with the 16 code bytes as input key material, the slot `salt` as salt and the
ASCII `info` string `mailstore/v1/recovery-kek`, with a 32-byte output.

## Wrapping the DEK

A slot wraps the DEK with XChaCha20-Poly1305: 32-byte KEK, the slot `nonce`, the DEK as
plaintext and the associated data below. The ciphertext is 32 bytes followed by the
16-byte tag, stored as `wrapped_dek`. Every seal draws a new salt and a new nonce.

Associated data is the concatenation of these parts, in order:

| Part | Bytes |
|---|---|
| prefix | ASCII `mailstore-vault/v1/` (19 bytes) |
| slot label | ASCII `password` or `recovery` |
| separator | one byte `0x00` |
| archive id | 16 raw bytes |
| salt | 16 raw bytes of the slot salt |
| Argon2id parameters | password slot only: `memory_kib`, `iterations`, `parallelism`, each a 32-bit little-endian integer (12 bytes) |

The associated data ties a slot to its archive, kind, salt and parameters. A change to
any of them, such as a different archive id, a lowered iteration count or a slot copied
from another archive, makes the authentication fail. A failed authentication is reported
as `InvalidCredentials`, the same error as a wrong password, so the caller cannot tell a
wrong secret from a tampered header.

## Unlock and password change

`unlock` takes either the password or the recovery code. A plaintext vault returns
`NotEncrypted`. A recovery code with no recovery slot returns `InvalidCredentials`.

`change_password` runs these steps in order. A plaintext vault returns `NotEncrypted`
first.

1. Reject an empty new password with `EmptyPassword` and out-of-bounds Argon2id
   parameters with `KdfParamsOutOfBounds`. This happens before any key derivation, so a
   bad request costs no Argon2id run.
2. Unlock with the current credential. It can be the recovery code, which resets a
   forgotten password.
3. Seal a new password slot for the same DEK, with a new salt, a new nonce and the given
   Argon2id parameters, and replace the old password slot.

The recovery slot and the DEK stay unchanged. If any step fails, the header is not
modified.

## File I/O

`mailstore-store` reads and writes the header as `vault.json` in the archive root.

- `read_vault_header` opens the file without following links and reads at most 64 KiB.
  A longer file, a symbolic link or a directory returns `UnexpectedEntry`. A missing file
  returns `VaultMissing`. A malformed header returns `StoreError::Vault`.
- `write_new_vault_header` stages `.vault-<random>.partial` in the archive root, syncs it
  and publishes it without replacing anything. An existing `vault.json` returns
  `VaultExists` and stays intact.
- `replace_vault_header` stages the same way and replaces `vault.json` atomically.
  Password change uses it.
- Both writers sync the published file and the archive root directory.
- A staging file left by a crash is removed by `ArchiveLock::acquire`.

## What is never stored

- The DEK, the subkeys, the KEKs, the password and the recovery code in plaintext.
- A device slot. Binding a key to a device keystore is outside format version 1.

## Versioning

`version` is a single integer. A reader refuses any version other than the ones it
implements, with `UnsupportedVersion`, and does not guess at unknown fields. A change to
a field, a bound, a key derivation input or the associated data layout needs a new
version number.

## Test vectors

`crates/mailstore-vault/tests/vectors/` holds one vault created with the password in
`vault-v1-expected.json` and Argon2id parameters `{19456, 2, 1}`. The password is in
decomposed form (`e` followed by U+0301). The same vault must also unlock with the
composed form (U+00E9), which pins the NFC normalization.

- `vault-v1.json` is the header.
- `vault-v1-expected.json` holds the password, the printed recovery code and the three
  subkeys in lowercase hexadecimal.

`tests/known_answers.rs` unlocks the header with the password and with the recovery code,
compares the subkeys, and checks that rewriting the parsed header gives the same bytes.
These vectors pin the format against accidental change. They do not prove the primitives;
RustCrypto's own vectors and the independent HKDF vectors in the crate unit tests do.
A second implementation should reproduce the subkeys from the committed header.
