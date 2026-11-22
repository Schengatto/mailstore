# MAIL-22 Vault session lock state: implementation plan

**Goal:** the backend enforces the lock. Keys live only inside an unlocked `VaultSession`;
every data command fails with `CoreError::VaultLocked` while locked; locking on demand, on
idle timeout, on exit and on drop releases the subkeys (secrecy `SecretBox` zeroizes on
drop) and deletes the OS temp attachment directory.

**Spec:** board task MAIL-22 (description and Definition of Done) and
`docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md` §6.1 (temp files) and §6.2
(backend-enforced lock).

**Architecture:** new modules in `crates/mailstore-core` (no Tauri dependency), thin wiring
in `app/src-tauri/src/lib.rs`, one architecture page.

## Global Constraints

- Coding standard `docs/architecture/clean-code.md` is binding: file 180 lines, function 40,
  complexity 10, nesting 3, parameters 4; no `unwrap`/`expect` outside tests; no code
  comments (no doc comments either: `mailstore-core` is not a shareable library); English
  identifiers only; clippy `-D warnings`.
- Integration-test helpers (`crates/*/tests/**`) live inside a `#[cfg(test)]` module
  (`#[cfg(test)] mod support;` or inline `#[cfg(test)] mod support { ... }`): the
  `allow-unwrap-in-tests` setting does not cover free functions outside it. Never add
  `#[allow(...)]` attributes; if a shared helper is unused in one test crate, move it.
- New dependencies of `mailstore-core`: `mailstore-vault = { path = "../mailstore-vault" }`,
  `secrecy = "0.10.3"`, `thiserror = "2.0.21"` (same versions as `mailstore-vault`). No
  `tempfile`: tests build unique dirs under `std::env::temp_dir()`.
- Default idle timeout: 10 minutes (`Duration::from_secs(600)`). Timeout expires when idle
  time `>=` the limit.
- Lock always drops the keys first, then removes the temp directory; removing a missing
  directory is success. `lock()` is idempotent and always attempts the removal.
- Attachment file names are untrusted (they come from e-mail). Reject empty, `.`, `..`,
  and any name containing `/`, `\`, `:` or NUL with `CoreError::InvalidAttachmentName`.
- New identifiers that cspell does not know go in `cspell-words.txt` (lowercase, sorted).
  Local cspell from a worktree proves nothing (`.worktrees/**` is ignored); CI is the check.
- Per task, run only: the test files you wrote (`cargo test -p mailstore-core --test <name>`
  or `-p mailstore-app`), `cargo fmt`, and the source guard `cargo guard`. Do not run the full
  suite, `cargo lint` or builds of other crates.

---

### Task 1: Core vault session state machine

**Files:**
- Modify: `crates/mailstore-core/Cargo.toml` (dependencies above)
- Modify: `crates/mailstore-core/src/lib.rs`
- Create: `crates/mailstore-core/src/error.rs`, `clock.rs`, `idle_timeout.rs`,
  `unlocked_vault.rs`, `temp_attachments.rs`, `session.rs`
- Create: `crates/mailstore-core/tests/support/mod.rs`, `tests/vault_session.rs`,
  `tests/idle_timeout.rs`, `tests/locked_commands.rs`

**Public API (exact names):**

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("the vault is locked")]
    VaultLocked,
    #[error("the archive is encrypted: a credential is required")]
    CredentialRequired,
    #[error("invalid attachment file name")]
    InvalidAttachmentName,
    #[error(transparent)]
    Vault(#[from] mailstore_vault::VaultError),
    #[error("temporary attachment storage failed: {0}")]
    TempStorage(#[from] std::io::Error),
}

pub trait Clock { fn now(&self) -> std::time::Instant; }
pub struct SystemClock;                     // impl Clock with Instant::now()

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleTimeout { Never, After(Duration) }
// impl Default (After 600 s); fn has_expired(self, idle_for: Duration) -> bool

#[derive(Debug)]
pub struct UnlockedVault { archive_id: ArchiveId, subkeys: Option<Subkeys> }
// fn encrypted(header: &VaultHeader, credential: Credential<'_>) -> Result<Self, CoreError>
//    header.unlock(credential)? then derive_subkeys(&dek, header.archive_id())?; the Dek is
//    dropped at the end of the function.
// fn plaintext(header: &VaultHeader) -> Result<Self, CoreError>
//    VaultMode::Plaintext => subkeys None; VaultMode::Encrypted => CredentialRequired
// fn archive_id(&self) -> &ArchiveId;  fn subkeys(&self) -> Option<&Subkeys>

#[derive(Debug)]
pub struct TempAttachments { directory: PathBuf }
// fn new(directory: PathBuf) -> Self; fn directory(&self) -> &Path
// pub(crate) fn path_for(&self, file_name: &str) -> Result<PathBuf, CoreError>
//    validates the name, create_dir_all(directory), returns directory.join(file_name)
// pub(crate) fn clear(&self) -> std::io::Result<()>   remove_dir_all, NotFound is Ok

pub struct VaultSession<C: Clock> { clock, idle_timeout, temp_attachments, state }
// private enum SessionState { Locked, Unlocked { vault: UnlockedVault, last_activity: Instant } }
// fn new(clock: C, idle_timeout: IdleTimeout, temp_attachments: TempAttachments) -> Self  (Locked)
// fn is_locked(&self) -> bool
// fn idle_timeout(&self) -> IdleTimeout;  fn set_idle_timeout(&mut self, IdleTimeout)
// fn unlock(&mut self, vault: UnlockedVault) -> Result<(), CoreError>
//    calls self.lock()? first (clears the previous session's temp files), then Unlocked with
//    last_activity = clock.now()
// fn lock(&mut self) -> Result<(), CoreError>      state = Locked, then temp_attachments.clear()?
// fn enforce_idle_timeout(&mut self) -> Result<bool, CoreError>   true when it locked
// fn unlocked(&mut self) -> Result<&UnlockedVault, CoreError>
//    enforce_idle_timeout()? first; Locked => VaultLocked; else last_activity = now, Ok(vault)
// fn record_activity(&mut self) -> Result<(), CoreError>         = unlocked().map(|_| ())
// fn temp_attachment_path(&mut self, file_name: &str) -> Result<PathBuf, CoreError>
//    unlocked()? then temp_attachments.path_for(file_name)
// impl<C: Clock> Drop: best-effort self.lock()
```

Idle time is `clock.now().saturating_duration_since(last_activity)`. `lib.rs` re-exports
every public item above.

**Tests** (`tests/support/mod.rs` holds a cloneable `FakeClock` over
`Arc<Mutex<Instant>>` with `advance(Duration)`, Argon2 test params
`Argon2idParams { memory_kib: 19_456, iterations: 1, parallelism: 1 }` (the minimum that
`validate()` accepts, same as `TEST_PARAMS` in `crates/mailstore-vault/tests/vault_unlock.rs`), a unique temp dir helper, and session
builders):

`vault_session.rs`:
1. `new_session_is_locked`
2. `encrypted_unlock_exposes_subkeys` and `wrong_password_is_rejected` (`CoreError::Vault(VaultError::InvalidCredentials)`)
3. `plaintext_vault_has_no_subkeys`; `plaintext_open_of_encrypted_header_requires_credential`
4. `lock_on_demand_relocks_the_session`
5. `lock_deletes_temp_attachments` (write a file at `temp_attachment_path`, lock, dir gone)
6. `lock_without_temp_dir_succeeds`; `lock_twice_succeeds`
7. `drop_deletes_temp_attachments`
8. `unlock_over_unlocked_session_clears_previous_temp_files`
9. `unsafe_attachment_names_are_rejected` for `""`, `"."`, `".."`, `"../evil"`, `"a/b"`,
   `"a\\b"`, `"c:evil"`, `"a\0b"`

`idle_timeout.rs` (fake clock, `IdleTimeout::After(10 min)` unless stated):
1. `default_idle_timeout_is_ten_minutes`
2. `session_stays_unlocked_before_timeout` (advance 9 min 59 s, `enforce` returns false)
3. `session_locks_at_timeout` (advance 10 min, `enforce` returns true, `is_locked`)
4. `activity_resets_the_timer` (9 min, `record_activity`, 9 min, still unlocked)
5. `access_after_timeout_fails_and_deletes_temp_files` (`unlocked()` gives `VaultLocked`)
6. `never_timeout_keeps_session_unlocked` (advance 365 days)
7. `shorter_timeout_applies_to_the_running_session` (`set_idle_timeout(After(1 min))`)

`locked_commands.rs`: one table `DATA_COMMANDS: &[(&str, fn(&mut VaultSession<FakeClock>) -> Result<(), CoreError>)]`
listing every session-gated operation (`unlocked`, `record_activity`,
`temp_attachment_path("report.pdf")`). Tests: `every_data_command_fails_on_a_new_session`,
`every_data_command_fails_after_lock`, `every_data_command_fails_after_idle_timeout`; each
asserts `matches!(result, Err(CoreError::VaultLocked))` and names the command in the
assertion message. New data commands (MAIL-41) are added to this table.

**Commit:** `feat(core): add vault session lock state with idle timeout`

---

### Task 2: Idle watchdog and app wiring

**Files:**
- Create: `crates/mailstore-core/src/watchdog.rs`; Modify `crates/mailstore-core/src/lib.rs`
- Create: `crates/mailstore-core/tests/idle_watchdog.rs`
- Modify: `app/src-tauri/src/lib.rs`

**Core API:**

```rust
pub type SharedSession<C> = Arc<Mutex<VaultSession<C>>>;
pub fn lock_shared_session<C: Clock>(session: &Mutex<VaultSession<C>>) -> Result<(), CoreError>
pub fn spawn_idle_watchdog<C: Clock + Send + 'static>(
    session: &SharedSession<C>,
    interval: Duration,
) -> std::io::Result<std::thread::JoinHandle<()>>
```

- A poisoned mutex is recovered with `PoisonError::into_inner` (locking must still happen).
- The thread is named `vault-idle-watchdog`, holds only `Weak<Mutex<VaultSession<C>>>`, and
  loops: sleep `interval`; upgrade or return; lock the mutex; `enforce_idle_timeout()`
  (its error is ignored: keys are already dropped before the temp removal can fail).

**Tests** (`idle_watchdog.rs`, interval 10 ms, poll with a 2 s deadline, never a bare join):
1. `watchdog_locks_an_idle_session` (fake clock advanced past the timeout)
2. `watchdog_keeps_an_active_session_unlocked` (no advance, several intervals)
3. `watchdog_stops_when_the_session_is_dropped` (drop the only `Arc`, `is_finished()`)
4. `lock_shared_session_locks_and_clears_temp_files`
5. `lock_shared_session_recovers_a_poisoned_mutex` (poison by panicking inside a thread
   holding the guard, then lock)

**App wiring** (`app/src-tauri/src/lib.rs`), no new app tests (Tauri runtime; logic is
tested in core):
- `IDLE_CHECK_INTERVAL = Duration::from_secs(5)`.
- Build `VaultSession::new(SystemClock, IdleTimeout::default(),
  TempAttachments::new(std::env::temp_dir().join(format!("mailstore-{}", std::process::id()))))`
  inside `Arc<Mutex<_>>`.
- `spawn_idle_watchdog`, `.manage(Arc::clone(&session))`, then
  `Builder::build(tauri::generate_context!())` and `app.run(move |_, event| ...)` calling
  `lock_shared_session` on `RunEvent::Exit` (Tauri may exit the process without running
  destructors). Keep the existing `eprintln!` + `exit(1)` failure path for build errors and
  for a watchdog spawn error.
- Run `cargo test -p mailstore-app` once to prove it compiles.

**Commit:** `feat(app): lock the vault session on exit and run the idle watchdog`

---

### Task 3: Documentation and dictionary

**Files:**
- Create: `docs/architecture/vault-session.md`
- Modify: `CLAUDE.md` (under "Where the rest lives" add
  `- **Vault session**: \`docs/architecture/vault-session.md\`.` after the blob format line)
- Modify: `cspell-words.txt` (any new words from Tasks 1-3; lowercase, sorted)

`vault-session.md` (about 60 lines) covers: the two states and transitions (unlock, lock on
demand, idle timeout, exit, drop); what lock releases (subkeys via `SecretBox` zeroize on
drop; the DEK never outlives `UnlockedVault::encrypted`; temp attachment dir removed);
idle timeout rules (default 10 minutes, `>=` limit, activity = every gated call, watchdog
every 5 s in the app, lazy check on every access); temp attachment dir
`<os temp>/mailstore-<pid>` and the file-name rule; **the rule for new data commands**:
every core service takes `&UnlockedVault`, every Tauri data command obtains it through
`VaultSession::unlocked()`, and every new command is added to `DATA_COMMANDS` in
`crates/mailstore-core/tests/locked_commands.rs`. Plaintext archives use the same state
machine without subkeys.

**Commit:** `docs(core): document the vault session lock state`
