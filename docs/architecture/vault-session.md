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
  with the session's own `.lock`. It returns an `OpenTicket` that holds the session
  generation. Every `lock()` (on demand, idle timeout, exit, or a newer `begin_open`) bumps
  the generation, so `install(ticket, prepared)` refuses a stale ticket with `VaultLocked`
  and drops the prepared archive, which releases its archive lock. A `vault_lock` that
  arrives while Argon2 runs outside the mutex therefore leaves the session locked. When two
  opens overlap, the older one is refused.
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
- The idle time is the larger of the monotonic elapsed time (`Clock::now`) and the wall
  clock elapsed time (`Clock::wall`, default `SystemTime::now()`) since the last activity.
  The monotonic `Instant` does not advance while a Linux or macOS machine is suspended; the
  wall clock does, so a laptop closed overnight locks on the first check after the resume.
  A wall clock that moves backwards counts as zero elapsed and never extends the timeout. A
  forward clock jump only locks earlier.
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
  source). `TempAttachments::in_os_temp_dir()` builds the first path. A new random name is
  picked every time the directory is created, so after a lock the name cannot be predicted
  from an earlier one. Up to 8 occupied names are skipped before `TempStorage` is reported.
  A path fixed by `TempAttachments::new` (tests) is never re-randomized.
- It is created on first use, exclusively: an existing path is refused (kind
  `AlreadyExists`), never reused. On unix it has mode `0700`.
- Only the instance that created the directory removes it.
- Next to each directory lives a liveness file `mailstore-<hex>.lock` (mode `0600` on
  unix). It is created exclusively before the directory and holds an OS advisory lock
  (`File::try_lock`) for as long as the directory exists. `lock()` removes the directory,
  then the file. The OS drops the advisory lock when the process dies, however it dies.
- At startup the app calls `TempAttachments::sweep_stale(temp dir, 60 s)`. For every
  `mailstore-*.lock` regular file older than the grace period that the current user can open
  for writing and that no process holds, it removes the sibling directory (never through a
  symlink) and then the file. A held lock means a live instance and is skipped. The grace
  period covers an instance that is still between creating and locking the file. Errors are
  printed and never stop the start.
- File names come from e-mail and are untrusted. A name is rejected with
  `InvalidAttachmentName` when it is empty, `.` or `..`, or contains `/`, `\`, `:` or any
  ASCII control character (NUL included).
## Known limits

- When Tauri's `AppHandle::exit` falls back to `std::process::exit`, it skips
  `RunEvent::Exit` and runs no destructor. The temp files stay in the OS temp directory
  until the OS cleans it, and the subkeys are not zeroized.
- A crash, a panic, SIGKILL, or SIGTERM leaves decrypted attachments in the OS temp
  directory until the next start of the app, which sweeps them. Directories written by
  versions without a liveness file are not swept. The OS cleans them eventually.
- The idle timeout is evaluated on the next check, not at the suspend itself. The watchdog
  runs every 5 seconds, so after a resume the session locks within that interval. The
  time between resume and that check is the only exposure. There is no OS suspend hook
  (`PlatformServices`). OAuth access token expiry still uses `Instant`.
- Manual check of the suspend behaviour (Linux and macOS): unlock an archive, set the idle
  timeout to 1 minute, suspend the machine for more than 1 minute, resume, and observe that
  the vault is locked within about 5 seconds without any input.
- Manual check of the startup sweep: unlock, open an attachment, kill the app with
  `kill -9` (Windows: end the task), start the app again, and observe that the
  `mailstore-*` directory and its `.lock` file are gone from the OS temp directory.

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
