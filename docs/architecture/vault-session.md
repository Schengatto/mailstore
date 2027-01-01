# Vault session

How the running app holds an unlocked archive and gives it up again. It is implemented by
the `mailstore-core` crate (`VaultSession`, `UnlockedVault`, `IdleTimeout`,
`TempAttachments`) and wired into the Tauri app in `app/src-tauri/src/lib.rs`. Where this
text and the code disagree, the code is the source of truth; report the difference.

## States

A session is either **Locked** or **Unlocked**. A new session is Locked.

| Event | Effect |
|---|---|
| `unlock_encrypted(header, credential)` or `unlock_plaintext(header)` | Opens the vault first, so a wrong credential leaves a running session untouched. Then drops the previous state, tries to remove the previous temp directory, and becomes Unlocked. A failed removal is ignored and retried by the next lock. |
| `lock()` | Becomes Locked, then removes the temp directory. It reports a failed removal as `TempStorage`. It is idempotent. |
| Idle timeout | The next check calls `lock()`. See below. |
| App exit | `RunEvent::Exit` calls `lock_shared_session`. |
| Drop of the session | Best-effort `lock()`; the error is ignored. |

The session is the only way to unlock: no public function builds an `UnlockedVault` outside
it, so lock and the idle timeout reach every vault that exists.

An archive in plaintext mode uses the same state machine. Its `UnlockedVault` holds no
subkeys (`subkeys()` returns `None`). Opening an encrypted header as plaintext fails with
`CredentialRequired`.

## Archive ownership

The session owns the open archive: `Unlocked` holds `archive: Option<OpenArchive>` (root,
vault header, shared archive lock). The vault-only constructors `unlock_encrypted` and
`unlock_plaintext` leave it `None`; a data command then fails with `NoArchiveOpen`.

- `PreparedArchive::open` and `PreparedArchive::create` run outside the session mutex: they
  take the archive lock first, then derive keys and open the catalog, then start the
  heartbeat. `VaultSession::install` moves the result in.
- `begin_open()` locks the current state first, so reopening the same root never collides
  with the session's own `.lock`.
- `remembered()` returns the root and mode of the last installed archive. Only `install`
  sets it and `lock()` keeps it, so a credential alone can reopen it. It is not persisted.
- Core never calibrates Argon2id: `Protection::Password` carries the parameters.

## What lock releases

- The archive lock: `.lock` is removed (`release()`, or `Drop` as fallback).
- The subkeys. `Subkeys` wraps `SecretBox`, which zeroizes on drop. The DEK never outlives
  `unlock_encrypted`: it is derived into subkeys and dropped inside that function.
- The temp attachment directory, with every file in it.

Lock order: it drops the session's keys first, then revokes every sync lease, then releases
the archive lock, then removes the temp directory, and returns the first error. Either order
of the first two steps is safe because each lease keeps its own copy of the keys. The state
is already Locked when it returns.

## Sync leases

`begin_sync(account)` returns a `SyncLease`: an owned, movable value that the sync task keeps
for its whole run. The `OpenArchive` holds a registry with one entry per account.

- One lease per account: a second `begin_sync` fails with `SyncAlreadyRunning`. Two accounts
  can sync together. An unknown account fails with `AccountNotFound`; a locked session with
  `VaultLocked`.
- `LeaseId` comes from a per-session counter that survives `lock()`. `end_sync(id)` removes
  the entry only when the id matches, so a stale `end_sync` from a revoked lease cannot end a
  newer one.
- The lease owns a clone of the vault (its subkeys are shared through an `Arc`), the archive
  root and the shared archive lock. Its writes go through `SyncLease::enter()`, which takes
  the lease gate, returns `VaultLocked` once the lease is revoked, and checks the archive lock
  (`ArchiveLockLost`). The returned `LeaseGuard` holds the gate: a commit runs inside it.
- Lock order: session mutex, then lease gate. `lock()` and `OpenArchive::release` cancel each
  lease, take its gate (so an open commit finishes first), set it `Revoked`, and only then
  release the archive lock. A revoked lease cannot write, even though it still holds the keys.
- The keys held by the lease outlive the session lock until the sync task unwinds and drops
  the lease. Only the session's own copy is dropped at once; the `SecretBox` zeroizes when
  the last clone goes.
- `cancel_sync(account)` cancels that account's lease token and is a no-op without a lease
  (`VaultLocked` while locked).

Maintenance guards: `maintenance::vacuum` fails with `SyncInProgress` while any lease exists.
`accounts::delete`, `folders::delete` and `messages::purge_folder` fail with `SyncInProgress`
when the account (for folders, the folder's account) has a lease. Other accounts are not
affected.

## Idle timeout

- The default is 10 minutes (`IdleTimeout::default()`). `IdleTimeout::Never` disables it.
  The user can change the value while a session runs (`set_idle_timeout`).
- The session expires when the idle time is greater than or equal to the limit.
- Every gated call counts as activity and restarts the timer: `unlocked()`,
  `record_activity()`, `archive()` and `temp_attachment_path()`.
- The check is lazy and also periodic. Every gated call checks first. In the app, a
  watchdog thread (`spawn_idle_watchdog`) checks every 5 seconds. It holds only a `Weak`
  reference and stops when the session is dropped.
- An idle lock whose temp removal fails returns `TempStorage` once. The keys are already
  dropped, so later calls return `VaultLocked`.

## Temporary attachments

An attachment that the user opens in an external viewer is written to a temp directory.

- The directory is `<os temp>/mailstore-<32 random hex>` (16 bytes from the OS random
  source), chosen per run. `TempAttachments::in_os_temp_dir()` builds the path.
- It is created on first use, exclusively: an existing path is refused with `TempStorage`
  (kind `AlreadyExists`), never reused. On unix it has mode `0700`.
- Only the instance that created the directory removes it.
- File names come from e-mail and are untrusted. A name is rejected with
  `InvalidAttachmentName` when it is empty, `.` or `..`, or contains `/`, `\`, `:` or any
  ASCII control character (NUL included).

## Known limits

- When Tauri's `AppHandle::exit` falls back to `std::process::exit`, it skips
  `RunEvent::Exit` and runs no destructor. The temp files stay in the OS temp directory
  until the OS cleans it, and the subkeys are not zeroized.
- A crash, a panic, SIGKILL, or SIGTERM on Linux leaves decrypted attachments in the OS temp
  directory until the OS cleans it. Cleanup of stale directories at startup is tracked in
  MAIL-56.
- `SystemClock` uses `Instant`. On Linux and macOS it does not count time while the machine
  is suspended, so after a resume the session can stay unlocked for the rest of the
  timeout. On Windows sleep is normally counted. A suspend-aware clock is tracked in MAIL-56.

## Mode pinning

An attacker with write access to the archive media can replace `vault.json` with a
plaintext header and make the app open the archive as unencrypted. The app keeps a record
of its own to catch this. It is a mitigation against an accidental or opportunistic
downgrade, not a security boundary against an attacker who controls the media path (see
"Limits").

- `KnownArchives` (`crates/mailstore-core/src/known_archives`) keeps `known-archives.json` in
  the app data directory, never on the archive media. It lists the archives known to be
  encrypted: the canonical root path and the archive id. It holds no secret.
- The root key is the canonical path as a string. On Windows and macOS it is case-folded
  (a false match only blocks, which is the safe direction). Trailing separators, `..`,
  symlinks and junctions converge through canonicalization.
- A successful open of an encrypted archive records it, after the unlock and the catalog
  open. A create records it only after the header and the catalog are written; a failed
  record write removes the new archive again. Plaintext archives are never recorded.
- A plaintext header whose root or archive id is listed fails with
  `EncryptionDowngradeBlocked`. The check runs before the archive lock is taken, so a
  refused archive gets no lock file, and again under the lock. Nothing is written to the
  archive.
- A plaintext create on a root recorded as encrypted fails with the same error and writes
  nothing: the pin is never dropped silently. An encrypted create on a recorded root
  replaces the records of that root. Creating a plaintext archive there needs an explicit
  `forget` first.
- Failure mode is closed: a record that is unreadable, corrupt, of an unknown version or
  larger than 4 MiB fails the plaintext open, the encrypted open (after the unlock) and
  the create with `KnownArchivesUnavailable`. It never reads as "nothing known". The core
  error carries the cause (`RecordFailure`: kind of I/O error, corrupt, unsupported
  version), never a path. The UI text tells the user to delete `known-archives.json` until
  MAIL-43 adds a dialog.
- Removal, core only: `KnownArchives::forget(RootSource, Option<&ArchiveId>)` and
  `forget_archive_at(RootSource)` canonicalize the root and return whether a record was
  removed. `forget_archive_at` takes the archive id from the header found there, which is
  data from the media. `reset` deletes the whole file. There is no Tauri command: the
  UI that would call it arrives with MAIL-43, and the archive deletion of MAIL-25 calls
  `forget_archive_at`.
- The file is JSON, written atomically (staged, synced, renamed) and read with a size cap.

Limits:

- The pin is a path identity. The archive id key only covers honest copies and moves: an
  attacker writes a plaintext header with a fresh random id, so the id never matches.
- An attacker-side rename of the archive folder or of any ancestor, or a remount of the
  medium under another drive letter or mount point, gives a new root key and bypasses the
  pin on the same device. A removable medium that changes its drive letter is the common
  case. A case-only rename is covered on Windows and macOS only.
- The first open of an archive on a new device is unprotected: nothing is known yet.
- Moving the archive to another path on a device with a fresh app data directory is
  unprotected.
- A volume and directory identity (volume serial plus file index) as a third key would
  narrow the rename and remount gap. It is not implemented.
- Two app instances can lose an update of the record: the read-modify-write has a lock per
  process, not across processes. A lost update drops one pin until the archive is opened
  encrypted again.
- A plaintext header over an encrypted catalog still fails later, because the catalog key
  cannot be derived. The pin stops the downgrade before the vault layer trusts the header.

## Secret copies in memory

- Passwords and recovery codes are normalized, parsed and derived in buffers that are
  wiped on drop. Argon2's block memory is supplied by the caller and wiped after the
  derivation, also on error.
- Not covered: Argon2's internal stack temporaries, the iterator buffers of the NFC
  normalization (the decomposition and recomposition iterators keep up to four characters on the
  stack and spill to the heap for longer runs of combining marks), the zstd compression
  buffers, the IPC-layer copies of secrets (MAIL-72) and the OAuth token buffers (MAIL-73).

## Rule for new data commands

1. Every core service is a free function taking `&ArchiveAccess<'_>`. It never opens the
   archive by itself. A writer calls `access.ensure_writable()?` before its first write.
2. Every Tauri data command gets the access through `VaultSession::archive()`. That call
   enforces the idle timeout, returns `VaultLocked` when locked, then `NoArchiveOpen` when no
   archive is open, then records the activity. A locked session never reports
   `NoArchiveOpen`.
3. Every new data command is added to the `DATA_COMMANDS` table in
   `crates/mailstore-core/tests/locked_commands.rs`. The table is tested on a new
   session, after `lock()` and after the idle timeout; each command must return
   `VaultLocked`.
