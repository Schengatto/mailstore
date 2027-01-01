# Archive lock

How one app instance becomes the only writer of an archive folder. It is implemented by
`ArchiveLock` in `mailstore-store` (`src/archive_lock/`) and the heartbeat thread
`spawn_lock_heartbeat` in `mailstore-core`. The Tauri app wiring is MAIL-43. Where this text
and the code disagree, the code is the source of truth; report the difference.

The lock is a heartbeat file, not an OS file lock. It works the same on Windows, Linux and
iOS, on exFAT and NTFS, survives a drive moved between machines, and tells the UI who
holds the archive.

## Lock file

`<archive>/.lock`, UTF-8 JSON, at most 4 KiB (`MAX_LOCK_BYTES`):

```json
{
  "format": "mailstore-lock",
  "version": 1,
  "device_id": "9f3c...(32 hex)",
  "pid": 4242,
  "owner_token": "1b7e...(32 hex)",
  "acquired_at_ms": 1795000000000,
  "heartbeat_at_ms": 1795000030000
}
```

- Times are Unix epoch milliseconds from the writer's wall clock (`WallClock`, separate from
  the monotonic `mailstore_core::Clock`). They are bounded to `MAX_EPOCH_MS`
  (9999-12-31T23:59:59.999Z): a larger or unrepresentable value makes the record
  unreadable, never a panic.
- `owner_token` is 16 random bytes per acquisition. The token, not the pid, decides
  ownership.
- `device_id` is 16 random bytes created once per installation.
- A file that is larger than 4 KiB, not UTF-8, not valid JSON, has another `format` or a
  `version` other than 1, an invalid hex `device_id` or `owner_token`, or an unknown field
  (`deny_unknown_fields`) is **unreadable**. It counts as held by an unknown holder
  (`LockHolder::is_readable()` is false, `device_id()` and `pid()` are `None`) whose
  heartbeat time is the file's modification time.
- The file is read with a bounded read and a strict parse. Every write goes to a
  `.lock-<random>.partial` file in the archive root, is fsynced, then published: no-clobber
  when acquiring, replace when refreshing or taking over. The archive root is then synced.

## Constants

| Name | Value | Meaning |
|---|---|---|
| `HEARTBEAT_INTERVAL` | 30 s | How often the holder refreshes. Four missed beats before stale. |
| `STALE_AFTER` | 120 s | Age of the heartbeat after which a lock is stale. |

## Rules

**Stale.** `stale = now - heartbeat_at > 120 s` on the opener's wall clock. Exactly two
minutes is not stale. A heartbeat in the future is not stale.

**Acquire** `ArchiveLock::acquire(archive_root, owner, clock)`:

1. A missing archive root or drive gives `StoreError::ArchiveUnavailable`.
2. A fresh record is published with no-clobber.
3. If `.lock` exists, the call returns `ArchiveInUse { holder, stale }`. Nothing is written.
4. Leftover `.lock-*.partial` files in the root are removed and the `blobs/` temp files are
   swept. A sweep error releases the lock and is returned: the archive does not open
   half-checked.

**Take over** `ArchiveLock::take_over(archive_root, owner, clock, observed_holder)`:

1. `.lock` is read again. Its SHA-256 fingerprint must equal the one of `observed_holder`
   and it must still be stale. Otherwise the call returns `ArchiveInUse` with the current
   holder. A missing `.lock` means a plain `acquire`.
2. Our record replaces the file, the file is read again and our token must be in it.
   Otherwise the call returns `ArchiveInUse` with whoever won.
3. The sweep runs as in acquire step 4.

`observed_holder` is the confirmation. The UI can only get it from an `ArchiveInUse`
answer, shows it to the user and passes back what the user confirmed. If the holder
heartbeats in between, the fingerprint changes and the takeover is refused. A fresh lock
is never taken over. An unreadable lock can be taken over once its modification time is
older than the stale window.

**Refresh** `refresh()`, called by the heartbeat thread:

- The archive root is missing (drive unplugged): `ArchiveUnavailable`. The lock is not
  marked lost and the next tick retries.
- The root is present but `.lock` is missing, foreign or unreadable: the lock is marked
  lost and `ArchiveLockLost` is returned. The file is never touched.
- The record is ours: it is replaced with `heartbeat_at = now` and `now` becomes the last
  confirmed heartbeat.
- Any other I/O error is returned as is and the lock is not marked lost.

**Ensure held** `ensure_held()` is a check without I/O. It returns `ArchiveLockLost` when
the lock was marked lost, or when 120 s have passed on our clock without a confirmed
heartbeat. From then on any other opener may legitimately take over, so the holder must
stop writing even if it never saw the takeover.

**Release** `release(self)` and `Drop` (best effort) delete `.lock` only if it still has our
token. A lost lock is never deleted.

**Heartbeat thread** `spawn_lock_heartbeat(&SharedArchiveLock, interval)` mirrors
`spawn_idle_watchdog`: the thread is named `archive-lock-heartbeat`, holds a `Weak`
reference and refreshes every `interval`. It returns when the lock is dropped or after
`ArchiveLockLost`. Every other error, `ArchiveUnavailable` included, is ignored and the
loop continues. The thread exits silently on `ArchiveLockLost`: the app sees the loss only
through `ensure_held()` or `JoinHandle::is_finished()`. A periodic check of one of the two
is the way to show the loss in the UI.

## Device id

`DeviceId::load_or_create(path)` reads 32 hex characters from the file. A missing file is
created with `create_new` and fresh random bytes; a concurrent creator loses `create_new`
and re-reads. Invalid content is replaced by a new id. The app chooses the path. Losing the
id only makes our own old locks look foreign, which the stale rule already handles.

## Known limits

- No pid-liveness check. After a crash on the same machine, a restart waits up to two
  minutes. A follow-up task is proposed.
- Staleness depends on wall clocks. A skew between devices larger than two minutes can make
  a live lock look stale to another device. The takeover still needs confirmation and the
  old holder stops writing at its next refresh.
- Two takers that confirm at the same instant can both pass the re-read. The loser learns
  on its next refresh.
- A heartbeat in the future is never stale. This is by design: it protects a live device
  whose clock runs ahead from a takeover that would create two writers. The same holds for
  an unreadable lock whose file time is in the future. A device with a wrongly set clock
  that crashed, or a planted file, can therefore leave a `.lock` that cannot be taken over
  in the app. To recover, close MailStore on every device, then delete `<archive>/.lock` by
  hand. A follow-up is proposed.
- The guarantees hold for local and removable drives. Network shares and cloud-sync folders
  (OneDrive, Dropbox) are outside them. `refresh`, release and the `take_over` confirmation
  read, compare, then write or remove. On such a share another device can act inside that
  window. Two peers can then overwrite each other's fresh lock and both write for up to one
  heartbeat (30 s). Impact is integrity only: a stale writer notices at its next refresh,
  and the spec accepts it. MAIL-43 should warn the user when the archive sits in such a
  folder.
- If `.lock` vanishes twice during acquire or take over, the call returns an I/O error
  (`WouldBlock`).

## Wiring (MAIL-41)

`mailstore-core` wires the lock into the vault session. MAIL-43 keeps only the dialogs.

- Owner: the app loads `DeviceId::load_or_create(<app_data_dir>/device-id)` once at startup
  and passes `LockOwner::current(device_id)` to every open and create call. The session does
  not store it.
- Pin check: `PreparedArchive::open` reads the header and refuses a downgraded one
  (`EncryptionDowngradeBlocked`) before it takes the lock, so a refused archive gets no
  lock file, then reads and checks it again under the lock. A header that cannot be read
  is left to the locked read, so `ArchiveInUse` and `ArchiveNotFound` keep their order.
- Acquire before unlock: `PreparedArchive::open` and `PreparedArchive::create` call
  `ArchiveLock::acquire(archive_root, owner, SystemWallClock)` before the key derivation.
  This also sweeps temp files. With a confirmed takeover, `OpenRequest::takeover` makes it
  call `ArchiveLock::take_over` with the holder.
- Heartbeat: it starts after the catalog opens, through `spawn_lock_heartbeat(&lock,
  HEARTBEAT_INTERVAL)` on a `SharedArchiveLock`. Any earlier error drops the lock, which
  releases it.
- Guard writes: `ArchiveAccess::ensure_writable()` calls `ensure_held()`. A lost lock gives
  `ArchiveLockLost`.
- Release: `VaultSession::lock()` drops the keys, then releases the lock (`Arc::try_unwrap`,
  `Mutex::into_inner` with poison recovery, `release()`; `Drop` if another reference
  exists), then clears the temp files. It runs on explicit lock, idle timeout, app exit and
  session drop.

MAIL-43 still owns:

- The in-use dialog: on `ArchiveInUse { holder, stale }` show the holder (device id, pid,
  heartbeat time, `is_readable`) and `stale`. Only a stale holder offers "take over".
- A new `ArchiveInUse` after a confirmed takeover means the holder changed: show the dialog
  again.
- The lost-lock notice. The heartbeat thread exits silently on loss, so poll
  `ensure_writable()` on a timer to show it.
- Unplugged drive: `ArchiveUnavailable` from `refresh` is not a loss. Use the existing
  "drive missing" UI.
