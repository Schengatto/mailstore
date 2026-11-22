# Vault session

How the running app holds an unlocked archive and gives it up again. It is implemented by
the `mailstore-core` crate (`VaultSession`, `UnlockedVault`, `IdleTimeout`,
`TempAttachments`) and wired into the Tauri app in `app/src-tauri/src/lib.rs`. Where this
text and the code disagree, the code is the source of truth; report the difference.

## States

A session is either **Locked** or **Unlocked**. A new session is Locked.

| Event | Effect |
|---|---|
| `unlock(vault)` | Drops any previous state, tries to remove the previous temp directory, then becomes Unlocked. It cannot fail: a failed removal is ignored and retried by the next lock. |
| `lock()` | Becomes Locked, then removes the temp directory. It reports a failed removal as `TempStorage`. It is idempotent. |
| Idle timeout | The next check calls `lock()`. See below. |
| App exit | `RunEvent::Exit` calls `lock_shared_session`. |
| Drop of the session | Best-effort `lock()`; the error is ignored. |

An archive in plaintext mode uses the same state machine. Its `UnlockedVault` holds no
subkeys (`subkeys()` returns `None`). Opening an encrypted header as plaintext fails with
`CredentialRequired`.

## What lock releases

- The subkeys. `Subkeys` wraps `SecretBox`, which zeroizes on drop. The DEK never outlives
  `UnlockedVault::encrypted`: it is derived into subkeys and dropped inside that function.
- The temp attachment directory, with every file in it.

Lock drops the keys first, then removes the directory. If the removal fails, the keys are
already gone.

## Idle timeout

- The default is 10 minutes (`IdleTimeout::default()`). `IdleTimeout::Never` disables it.
  The user can change the value while a session runs (`set_idle_timeout`).
- The session expires when the idle time is greater than or equal to the limit.
- Every gated call counts as activity and restarts the timer: `unlocked()`,
  `record_activity()` and `temp_attachment_path()`.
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
- Known limit: when Tauri's `AppHandle::exit` falls back to `std::process::exit`, it skips
  `RunEvent::Exit`. The files then stay in the OS temp directory until the OS cleans it.

## Rule for new data commands

1. Every core service takes `&UnlockedVault`. It never opens the archive by itself.
2. Every Tauri data command gets the vault through `VaultSession::unlocked()`. That call
   enforces the idle timeout and records the activity.
3. Every new data command is added to the `DATA_COMMANDS` table in
   `crates/mailstore-core/tests/locked_commands.rs`. The table is tested on a new
   session, after `lock()` and after the idle timeout; each command must return
   `VaultLocked`.
