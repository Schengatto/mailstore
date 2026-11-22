# MailStore — Rust port design (Windows, Linux, iOS)

Status: draft · Date: 2026-11-22 · Board: project `MAIL`, milestones M1/M2/M3

Repository: `Schengatto/mailstore` (this repo, clean start). Legacy Electron app:
`Schengatto/mailstore-linux`, frozen to critical fixes. Paths under `mailstore-electron/`
in this document refer to the legacy repo. Coding standards: `docs/architecture/clean-code.md`.

## 1. Intent

MailStore is a read-only IMAP archiver. The archive must be portable: it lives on a
USB stick or an external disk, opens on any of the user's devices, and can be fully
encrypted with a password. The legacy implementation (Electron + TypeScript, under
`mailstore-electron/`) works on Linux and Windows, but:

- only IMAP passwords can be encrypted; `catalog.db` (including the full-text shadow
  table holding every body and attachment text), every `.eml` blob and every opened
  attachment are plaintext on the stick;
- the lock screen is enforced only in the renderer, so the backend serves data while locked;
- there is no OAuth, so Outlook.com no longer works and Gmail/Yahoo need app passwords;
- Electron cannot target iOS.

The port moves the backend to Rust and keeps one codebase that ships to Windows, Linux
and iOS, so that a fix lands once and reaches every distributed build.

## 2. Goals, non-goals, anti-goals

Goals
- Feature parity with the Electron app (section 9), then retire it.
- Whole-archive encryption at rest: database, full-text index, message blobs,
  credentials, OAuth tokens, temp files.
- Archive portable across Windows, Linux and iOS devices without conversion.
- Connect the most widely used providers, including OAuth2 where the provider requires it.
- One source tree, one test suite, one release pipeline for all targets.
- English-only codebase.

Non-goals
- Sending mail, writing to the server, two-way sync.
- Android and macOS as milestones (Tauri supports both; they can be added later from the
  same code at the cost of packaging only).
- Multi-user or concurrent writers on the same archive.

Anti-goals (a failure even if it technically works)
- Any IMAP command that mutates server state (STORE, EXPUNGE, COPY, MOVE, APPEND, DELETE,
  CREATE, RENAME, SELECT followed by body fetch without PEEK).
- Custom or unreviewed cryptography; plaintext leaking to disk while the archive is encrypted.
- Platform forks of business logic: a behaviour that differs per OS outside the thin
  platform adapter layer.
- Losing data from an existing Electron archive during migration.

## 3. Constraints

- Archive media: exFAT is the recommended filesystem (readable on Windows, Linux, macOS,
  iOS). NTFS and ext4 work on their native OS only.
- iOS can only reach external storage through the Files app (document picker plus
  security-scoped bookmarks) and limits background execution.
- Gmail OAuth uses the restricted scope `https://mail.google.com/`; a public app needs
  Google verification and a CASA security assessment. App passwords remain the fallback
  until verification is done.
- Microsoft has disabled basic authentication for Outlook.com/Hotmail IMAP: OAuth2
  (XOAUTH2) is mandatory for those accounts.
- iOS builds need macOS runners, an Apple Developer account and an export-compliance
  declaration for encryption.
- Windows 10/11 ship the WebView2 runtime; Linux needs WebKitGTK 4.1.

## 4. Approaches considered

| Approach | Trade-off | Verdict |
|---|---|---|
| A. Tauri 2 + Rust core + existing React UI | One Rust core and one React UI for desktop and iOS; WebView differs per OS (WebView2 / WebKitGTK / WKWebView) | **Chosen** |
| B. Pure Rust GUI (egui, iced, slint) | Smallest binary, no WebView; cannot render HTML email faithfully, full UI rewrite, weak iOS story | Rejected: HTML email rendering is a core feature |
| C. Keep Electron, add Rust via N-API | Least rewrite; no iOS, archive encryption still split across two languages | Rejected: blocks M3 |
| D. Native UI per platform (WinUI, GTK, SwiftUI) over a Rust core | Best platform fit; three UIs to maintain, every UI fix done three times | Rejected: contradicts "one intervention, every build" |

## 5. Architecture

### 5.1 Repository layout (Cargo + pnpm monorepo)

```
crates/
  mailstore-vault/      key hierarchy, key slots, AEAD blob streams, header format
  mailstore-store/      SQLCipher catalog, migrations, blob store, FTS5 search
  mailstore-imap/       read-only IMAP client wrapper, sync engine
  mailstore-providers/  provider catalog (data file), autoconfig, OAuth2 flows
  mailstore-parse/      MIME parsing, attachment text extraction
  mailstore-core/       application services; the only API the shell calls
app/
  src-tauri/            Tauri 2 shell: commands, events, platform adapters (desktop + iOS)
  ui/                   React renderer (migrated from mailstore-electron/src/renderer)
providers/catalog.toml  provider definitions, shared by every target
```

Rules:
- `mailstore-*` crates have no dependency on Tauri and compile for every target
  (`x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-apple-ios`).
- Platform-specific code lives only in `app/src-tauri/src/platform/{windows,linux,ios}.rs`
  behind one trait (`PlatformServices`: app-data dir, OS keystore, open-with, file picker,
  removable-media detection). Everything else is shared.
- The UI never talks to the OS: it calls typed commands only.

### 5.2 "One fix, every build"

- Single version for the whole repo, driven by Conventional Commits and release-please.
- IPC contract defined once in Rust; TypeScript bindings generated with `tauri-specta`
  and checked in CI (a stale binding fails the build).
- One CI workflow, matrix `windows-latest`, `ubuntu-22.04`, `macos-latest`: `cargo fmt`,
  `clippy -D warnings`, `cargo test` for every crate on every OS, UI lint/typecheck/vitest,
  then a `tauri build` smoke per target.
- One release workflow, triggered by the release tag, builds every artifact from that
  exact commit:
  - Windows: NSIS installer (auto-update via `tauri-plugin-updater`, signed update
    manifests) and portable `.exe` zip (in-app update notice, manual replace).
  - Linux: AppImage (auto-update) and `.deb`.
  - iOS: TestFlight upload via App Store Connect API; store updates.
- Provider catalog and translations are data files: adding a provider or fixing a string
  is a data change shipped by the same pipeline.

### 5.3 English-only codebase

- Identifiers, comments, docs, commit messages, logs and error codes are English.
- User-facing text goes through i18n (`i18next`): `en` is the source locale, `it` is a
  translation file. No literal UI strings in components (ESLint rule).
- CI runs `cspell` with the English dictionary over code and docs, excluding locale files.
- Italian UI strings and `GUIDA.md` from the legacy repo are translated when ported;
  legacy specs stay in the legacy repo.
- Function size, complexity, nesting, parameters and comments follow
  `docs/architecture/clean-code.md`, enforced by clippy, ESLint and source-reading guards.

## 6. Archive format v1 (portable, optionally encrypted)

### 6.1 Layout

```
<any-drive>/MailStore/
  vault.json        header: format version, archive id, encryption mode, KDF params, key slots
  catalog.db        SQLCipher database (plain SQLite when encryption is off)
  blobs/<2 hex>/<64 hex>.msb   one file per unique message
  .lock             single-writer lock: device id, pid, heartbeat timestamp
```

No temp directory on the archive media. Attachments opened externally go to the OS temp
dir, encrypted mode refuses "open with external app" unless the user confirms, and the
temp files are deleted on lock and on exit.

### 6.2 Encryption (default on at creation, opt-out with an explicit warning)

- Data Encryption Key (DEK): 256-bit random, generated once per archive.
- Subkeys via HKDF-SHA256 from the DEK: `db-key`, `blob-key`, `blob-name-key`.
- Key slots in `vault.json` wrap the DEK with XChaCha20-Poly1305:
  - password slot: KEK = Argon2id(password, 16-byte salt); default m=64 MiB, t=3, p=1,
    calibrated at creation to about 1 s on the creating device; parameters stored in the
    slot and bounded on read (anti-DoS, same idea as today's scrypt bounds);
  - recovery slot: a 128-bit recovery code shown once at creation (printable);
  - device slots are never stored on the media: "remember on this device" wraps the DEK
    with a key held in Windows DPAPI / Linux Secret Service / iOS Keychain (Face ID).
- Password change re-wraps the DEK only; no data is re-encrypted.
- `catalog.db`: SQLCipher 4 (rusqlite `bundled-sqlcipher-vendored-openssl`) keyed with
  `db-key` as a raw key. This covers metadata, FTS5 index, credentials and OAuth tokens.
- Blobs: zstd-compressed RFC822 source, encrypted with XChaCha20-Poly1305 STREAM
  (64 KiB chunks, chunk index and final flag in the nonce, archive id as associated data).
- Blob names: HMAC-SHA256(`blob-name-key`, SHA-256(raw message)), so the file listing
  does not reveal which known message is stored. The dedup key in the DB stays the plain
  SHA-256, which lives inside the encrypted DB.
- Crates: RustCrypto `chacha20poly1305`, `argon2`, `hkdf`, `hmac`, `sha2`; `zeroize` and
  `secrecy` for key material. No custom primitives.
- The lock is enforced in the backend: while locked every data command returns
  `VaultLocked`, and keys are zeroized on lock, idle timeout and exit.
- Encryption on/off for an existing archive is a background re-encrypt job that writes a
  new archive alongside and swaps atomically.

### 6.3 Portability and durability

- `journal_mode=DELETE`, `synchronous=FULL` on the archive DB: no `-wal`/`-shm` left
  behind when a stick is pulled; commits are batched per 50 messages as today.
- `.lock` prevents two devices or instances writing at once; a stale lock (heartbeat older
  than 2 min) can be taken over after a prompt.
- File names are ASCII hex only; no OS-specific paths are stored in the archive.
- The list of known archives is per device, in the OS app-data dir (`%APPDATA%`,
  `$XDG_DATA_HOME`, iOS app container), never on the media.
- Schema migrations are forward-only, versioned, and refuse to open an archive from a
  newer app version with a clear message.

## 7. Sync, providers, parsing

### 7.1 Read-only IMAP

- `async-imap` on tokio + `tokio-rustls`.
- A `ReadOnlySession` wrapper exposes only LOGIN/AUTHENTICATE, LIST, EXAMINE, STATUS,
  UID SEARCH, UID FETCH with `BODY.PEEK[]`, LOGOUT. Mutating commands cannot be expressed.
- A fake IMAP server test asserts that no mutating command is ever sent.
- Incremental logic kept from today (UIDVALIDITY + UIDNEXT, 5000-UID chunks), fixing:
  folder recursion with the real hierarchy delimiter, guard against concurrent sync of the
  same account, parallel sync across accounts.

### 7.2 Providers

`providers/catalog.toml` entries: id, display name, domains, IMAP host/port/TLS,
auth methods, help link. Initial catalog: Gmail, Outlook.com/Hotmail/Live, Microsoft 365,
Yahoo, iCloud Mail, AOL, GMX, Web.de, Zoho, Fastmail, Proton Mail (via Bridge, localhost),
Libero, Virgilio, Tiscali, Alice/TIM, Aruba, generic IMAP.

Unknown domains: Mozilla ISPDB autoconfig, then DNS SRV (RFC 6186), then manual entry.

Auth methods: password, app password, OAuth2 XOAUTH2 with PKCE:
- desktop: system browser plus loopback redirect;
- iOS: `ASWebAuthenticationSession` with a custom URL scheme.

Refresh tokens live in the encrypted DB. Client IDs are build-time config, never in the repo.

### 7.3 Parsing and search

- MIME: `mail-parser` (Stalwart). CID parts inlined as `data:` URIs as today.
- Attachment text: txt/html (`html2text`), docx (zip + `quick-xml`), pdf (`pdf-extract`),
  100 MB cap kept. Extraction runs in a sandboxed worker thread with a timeout.
- FTS5 `unicode61 remove_diacritics 2`, external-content table backed by an encrypted
  `message_text` table (replaces the contentless + shadow pair). User queries are escaped
  into FTS5 syntax instead of passed raw. Rebuild re-parses blobs (fixes the current bug
  that wipes body text).
- Email HTML: DOMPurify + CSP + sandboxed iframe in the UI, unchanged.

## 8. Migration from the Electron archive

An importer reads an existing `data/` folder (`catalog.db`, `blobs/`, `credentials.json`
or `credentials.enc` with scrypt N/r/p from its header) and writes a new v1 archive,
verifying the SHA-256 of every blob and the message counts per folder before reporting
success. The source is never modified.

## 9. Parity checklist (Electron feature → Rust command)

Every IPC channel in `mailstore-electron/src/preload/index.ts` maps to one Tauri command:
providers, accounts CRUD, folders list/count/rename/delete, messages list/get/content/
attachment/delete, search, sync start/cancel with progress events, vault lock/unlock/
password change, archive stats/integrity/vacuum/rebuild-fts, settings, open-external
(http/https/mailto only), open/save attachment, guide, preview windows, print.
Messages list gains pagination (today unbounded).

## 10. Milestones

- **M1 — Rust port: Windows.** All shared crates, archive format v1, sync, providers with
  OAuth, UI port, importer, Windows installer + portable build, auto-update. CI already
  runs the shared tests on Linux and macOS, so M2/M3 inherit a tested core.
- **M2 — Rust port: Linux.** AppImage + `.deb`, WebKitGTK rendering checks, Secret Service,
  removable-media paths, Electron retirement (final legacy release pointing to the new app
  and the importer, legacy repo archived after parity sign-off).
- **M3 — Rust port: iOS.** Tauri iOS target, responsive touch UI, Files/external-drive
  access, Keychain + Face ID, OAuth via ASWebAuthenticationSession, foreground sync,
  TestFlight → App Store.

## 11. Decisions taken without the owner (to confirm)

- "IOS" read as Apple iOS (iPhone/iPad). If macOS was meant, M3 shrinks to packaging only.
- Encryption on by default; plaintext archives still supported.
- UI keeps an Italian translation; only the code is English-only.
- Electron app frozen to critical fixes from now until M2 retirement.
- New repository `Schengatto/mailstore`, private until the first public release.

## 12. Left to the builder

Exact crate versions, Argon2id calibration thresholds, chunk size tuning, UI layout for
the iOS breakpoint, release-please configuration details.
