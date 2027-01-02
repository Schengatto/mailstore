# IPC contract

How the Rust backend and the React UI agree on commands, events and errors. The contract
lives in `app/src-tauri/src/ipc/` and is turned into the generated TypeScript file
`app/ui/src/bindings.ts` by `tauri-specta`. Never edit `bindings.ts` by hand. Where this text
and the code disagree, the code is the source of truth; report the difference.

## Layout

| File | Role |
|---|---|
| `ipc/mod.rs` | `contract_builder()` lists every command and event. `bindings_builder()` instantiates it for `Wry`. Errors use `ErrorHandlingMode::Result`. |
| `ipc/commands/` | The command functions, one file per area (`archive`, `vault`, `providers`, `accounts`, `oauth`, `settings`, `folders`, `messages`, `search`, `sync`), plus `open` (two-phase open), `sync_run` (the background run behind `sync_start`) and `runtime` (`blocking`, `with_archive`, `lock_session`). |
| `app/src-tauri/src/sync_events.rs` | `SyncEventSink`, the managed state that delivers `SyncProgressEvent` to the webview. Tests replace it with a recording sink. |
| `app/src-tauri/src/state.rs` | `AppState`: `providers` (catalog), `owner` (lock owner), `known_archives` (`Arc<KnownArchives>`, the pin record), `remote` (one `Arc<RemoteServices>` that holds the single `AccessTokens`), `platform` (`PlatformServices`). |
| `ipc/dto/` | Argument and result types shared with the UI. `Nullable<T>` is an alias of `Option<T>` that the generated TypeScript renders as `T \| null`. |
| `ipc/error/` | `IpcError`, the only error type a command returns, and the core, store, vault, oauth and imap mappings. |
| `ipc/paging.rs` | Generic `PageRequest<K>` and `Page<T, K>` for the paging contract. |
| `ipc/bindings.rs` | Renders and writes `bindings.ts` (`BINDINGS_RELATIVE_PATH`). |
| `ipc/tests/` | Contract tests, including the staleness test, and error serialization tests. |

## Add a command

1. Write the function in the matching file under `ipc/commands/` with `#[tauri::command]` and `#[specta::specta]`.
   It returns `Result<T, IpcError>`.
2. Add it to the `collect_commands!` list in `contract_builder()`.
3. Run `cargo bindings` (alias of the `export_bindings` example). It rewrites `bindings.ts`.
4. Commit `bindings.ts` together with the Rust change.

The UI calls `commands.<camelCaseName>()` from `app/ui/src/bindings.ts`.

## Events

Add an event type that derives `tauri_specta::Event` to the `collect_events!` list in
`contract_builder()`, then run `cargo bindings`.

### `SyncProgressEvent`

The only event. The UI listens with `events.syncProgressEvent.listen(...)` (wire name
`sync-progress-event`). The payload is `{ accountId: AccountKey, progress: SyncProgress }`.
`progress` is tagged by `kind`:

| `kind` | Fields |
|---|---|
| `Connecting` | none |
| `FoldersListed` | `total` |
| `FolderStarted` | `path`, `index`, `totalFolders`, `newMessages` |
| `MessageProgress` | `path`, `done`, `total` |
| `BatchCommitted` | `path`, `messages` |
| `MessageSkipped` | `path`, `uid`, `reason` (`MissingBody` or `Rejected`) |
| `FolderFinished` | `path`, `failure` (`Rejected`, `MissingUidValidity` or `null`) |
| `Finished` | `outcome`, `messagesAdded`, `placementsAdded`, `foldersCompleted`, `foldersFailed` (`{ path, code }[]`), `skipped` (`{ path, uid, reason }[]`), `skippedUnlisted` |

- `outcome` is `{ kind: "Completed" }`, `{ kind: "Cancelled", reason: "User" | "VaultLocked" }`
  or `{ kind: "Failed", error: IpcError }`.
- Every count is a `u32` that saturates, so it is a `number` in TypeScript. Paths are server
  folder names. No credential, message byte or error text crosses the boundary.
- `Finished` is always the last event of a run and is emitted only after the lease is
  released. The UI may call `sync_start` again from its handler without getting
  `SyncAlreadyRunning`.
- If the sync thread panics, the lease is still released and `Finished` carries
  `Failed { error: { code: "SyncInternal" } }`.
- Legacy `sync:progress` and `sync:status` both map to this one event.

## Errors

- Most `IpcError` variants are unit variants. `InvalidInput` and `ArchiveInUse` carry typed
  data, never text from an error source (see "Error codes").
- The enum uses `#[serde(tag = "code")]`, so the UI receives `{ code: "VaultLocked" }`.
- `From<CoreError>`, `From<StoreError>` and `From<VaultError>` map errors to a code. Messages
  and details never cross the boundary.
- The UI maps each code to a translated message. `errorMessage` in
  `app/ui/src/i18n/errorMessage.ts` takes any rejection and returns the text for an
  `InvalidInput` field or for another known code, and one generic text for everything else,
  plain strings included.
- The texts are in `app/ui/src/locales/<language>/errors.json`. The type check fails when a
  code or field has no English text, and the locale parity test fails when Italian differs
  in keys.

A command resolves to `{ status: "ok"; data }` or `{ status: "error"; error }`. In Result mode
the generated `typedError` rethrows only `Error` instances. Framework-level Tauri failures
(unknown command, permission denial, bad arguments) reject with a plain string. That string
arrives in `error` even though it is typed `IpcError`. UI code must narrow on `error.code` and
treat any other value as an unexpected failure.

## Staleness

The test `checked_in_bindings_match_rust_commands` renders the bindings from the Rust
contract and compares them with the checked-in file. It fails when a command, event or type
changed and `cargo bindings` was not run. CI runs it through `cargo test --workspace`.

## UI tests

`app/ui/src/ipc/vaultStatus.test.ts` uses `mockIPC` from `@tauri-apps/api/mocks` to check the
round trip through the generated bindings without a Tauri runtime.

## Commands

| Command | Arguments | Result | Kind |
|---|---|---|---|
| `archive_create` | `root: string`, `protection: ProtectionInput` | `CreatedArchive` (`recoveryCode`) | async |
| `archive_open` | `input: ArchiveOpenInput` (`root`, `credential`, `confirmTakeover`) | `VaultStatus` | async |
| `archive_stats` | none | `ArchiveStats` | async |
| `archive_integrity` | none | `IntegrityReport` | async |
| `archive_vacuum` | none | `null` | async |
| `archive_rebuild_fts` | none | `RebuildSummaryView` (`indexed`, `fallbacks`, `failures`) | async |
| `vault_status` | none | `VaultStatus` | async |
| `vault_unlock` | `credential: CredentialInput` | `VaultStatus` | async |
| `vault_lock` | none | `VaultStatus` | async |
| `vault_change_password` | `current: CredentialInput`, `newPassword: string` | `null` | async |
| `providers_list` | none | `Provider[]` | sync |
| `providers_get` | `id: string` | `Provider \| null` | sync |
| `providers_resolve` | `email: string` | `Provider \| null` | sync |
| `accounts_list` | none | `Account[]` | async |
| `accounts_get` | `id: AccountKey` | `Account` | async |
| `accounts_create` | `input: AccountCreateInput` | `Account` | async |
| `accounts_update` | `id: AccountKey`, `input: AccountUpdateInput` | `Account` | async |
| `accounts_delete` | `id: AccountKey` | `null` | async |
| `accounts_authorize_oauth` | `request: OAuthAuthorizeInput` | `Account` | async |
| `settings_get` | none | `SettingsView` | async |
| `settings_set` | `update: SettingUpdateInput` | `SettingsView` | async |
| `folders_list` | `accountId: AccountKey` | `Folder[]` ordered by `path`, each with its computed `parentId` | async |
| `folders_count_messages` | `folderId: FolderKey`, `recursive: boolean` | `MessageCount` (distinct messages) | async |
| `folders_rename` | `folderId: FolderKey`, `displayName: string \| null` | `Folder` | async |
| `folders_delete` | `folderId: FolderKey` | `MessageCount` (messages removed) | async |
| `messages_list` | `folderId: FolderKey`, `page: PageRequest<MessageCursor>` | `Page<MessageSummary, MessageCursor>` | async |
| `messages_get` | `messageId: MessageKey` | `MessageDetail` | async |
| `messages_get_content` | `messageId: MessageKey` | `MessageContentView` | async |
| `messages_get_attachment` | `messageId: MessageKey`, `index: number` | `ArrayBuffer` (raw frame, see below) | async |
| `messages_delete` | `messageId: MessageKey` | `null` | async |
| `messages_delete_folder` | `folderId: FolderKey` | `MessageCount` (messages removed) | async |
| `search_query` | `query: string`, `page: PageRequest<SearchCursor>` | `Page<MessageSummary, SearchCursor>` | async |
| `sync_start` | `accountId: AccountKey` | `null` | async |
| `sync_cancel` | `accountId: AccountKey` | `null` | async |

- `CredentialInput` is `{ kind: "none" } | { kind: "password", password } | { kind: "recoveryCode", code }`.
- `ProtectionInput` is `{ kind: "password", password } | { kind: "plaintext" }`.
- Secrets arrive as strings, are moved into secret types in the first lines of the blocking
  closure, and are never logged or echoed.
- `AccountKey`, `FolderKey` and `MessageKey` wrap an `i64`; `MessageCount` wraps a
  `u64`. Each serializes transparently and is typed `number` in TypeScript, because
  `specta-typescript` forbids a bare `i64` or `u64`. Every other `i64` field uses
  `#[specta(type = specta_typescript::Number)]`.
- `folders_rename` sets only the archive-local display name. `null`, an empty name or a name of
  only whitespace clears it. The IMAP `path` never changes and nothing is sent to the server.
- `folders_delete` removes the folder and its descendants. `folders_delete` and
  `messages_delete_folder` keep a message that is also placed in a folder outside the
  subtree. `messages_delete_folder` empties the subtree and keeps the folder rows. Both
  return the number of messages removed.
- `messages_delete` removes the message from every folder.
- `search_query` returns an empty page, not an error, for a query with no searchable word.
- `SettingUpdateInput` is `{ key: "theme", value }`.
- `vault_lock` is not a data command. It works while locked and is idempotent.
- `OAuthAuthorizeInput` is `{ kind: "new", providerId, displayName, username }` or
  `{ kind: "existing", accountId }`. `new` creates an OAuth account (an account without a
  password row) and `existing` re-authorizes one. The command opens the system browser through
  `PlatformServices`, waits for the loopback redirect and checks the identity with one IMAP
  login before it saves anything. Tokens never cross IPC.
- `MessageContentView` is `{ bodyText, textTruncated, bodyHtml: string | null, htmlOmitted,
  attachments: AttachmentView[], attachmentsOmitted }`. `AttachmentView` is `{ index,
  fileName, contentType, size }`. Caps: `bodyText` 2 MiB (cut on a UTF-8 boundary, then
  `textTruncated`), `bodyHtml` 16 MiB (above that `null` and `htmlOmitted`), 1 000
  attachments (the rest counted in `attachmentsOmitted`). The HTML and the file names are
  not sanitized; the viewer must do it (MAIL-45). A parser panic gives `MessageUnparsable`.
- `messages_get_attachment` returns the attachment at `index`, the `AttachmentView.index` of
  the content view, as one raw frame: a little-endian `u32` with the length of the header,
  the header as UTF-8 JSON (`AttachmentHeader`: `{ fileName, contentType }`, the name already
  passed through `safe_file_name` and the type reduced to a plain `type/subtype` or
  `application/octet-stream`), then the decoded bytes. `decodeAttachmentPayload` in
  `app/ui/src/ipc/attachmentPayload.ts` reads it and throws `AttachmentPayloadError` for a
  truncated or malformed frame. An unknown index is `AttachmentNotFound`,
  and more than `MAX_ATTACHMENT_BYTES` (100 MiB) is `AttachmentTooLarge`. The command writes
  nothing to disk.
- Raw transport choice. A `Vec<u8>` field would cross IPC as a JSON number array, several
  times the size of the attachment, and base64 adds a third plus a decode in the webview. A
  raw `InvokeResponseBody` arrives as an `ArrayBuffer`, but it carries no other data, so the
  name and type travel in the frame. `specta` cannot describe `tauri::ipc::Response`, so
  `AttachmentPayload` implements `IpcResponse` and declares its TypeScript type as
  `ArrayBuffer`. The raw body needs Tauri's custom protocol, which the CSP allows; its
  `postMessage` fallback delivers a number array, which the decoder also accepts.
- `archive_rebuild_fts` rebuilds the full-text index from the stored messages and returns
  counts only. It holds the session mutex for the whole call, like `archive_vacuum`, and
  fails with `SyncInProgress` while any sync runs.
- A rebuild is an administrative one-off and can be long. While it runs, every data command
  and the vault lock (idle timeout included) wait for the session mutex. Each message can
  spend about 30 seconds in attachment extraction, so hostile or very slow attachments are
  limited for the whole call: time above one second per message is added up, and after
  10 minutes of it the remaining messages are indexed without attachment text (running it
  again stops at the same place). The worst case is about 10 minutes, plus one second of
  extraction per message, plus reading, parsing and decoding.
- `sync_start` returns after one short mutex section, before any network work. Its only
  synchronous errors are `VaultLocked`, `NoArchiveOpen`, `AccountNotFound` and
  `SyncAlreadyRunning`. The run itself happens on `tauri::async_runtime::spawn_blocking`
  plus `block_on`. Everything later (IMAP failures, `ReauthorizationRequired`, `OAuthOffline`)
  arrives as `Finished { outcome: Failed { error } }`.
- `sync_cancel` is idempotent: without a running sync it does nothing. It fails with
  `VaultLocked` while locked. A running sync stops at its next cancellation point, commits
  the open batch first and ends with `Finished { outcome: Cancelled { reason: "User" } }`.
- OAuth rejection rule. A bearer token that IMAP rejects during sync surfaces as
  `ImapAuthenticationFailed`, never as a re-authorization prompt. `ReauthorizationRequired`
  is returned only when the account has no token record (or no refresh token), or when the
  provider rejects the refresh token (`invalid_grant`).

## Legacy parity

One item per legacy IPC channel or event of the Electron app. The owner is the command that
replaces it or the task that will. Owning tasks tick their items; nobody ticks an item on
behalf of another task.

- [ ] 1. `providers:list` -> `providers_list` (MAIL-41)
- [ ] 2. `providers:get` -> `providers_get` (MAIL-41)
- [ ] 3. `accounts:list` -> `accounts_list` (MAIL-41)
- [ ] 4. `accounts:get` -> `accounts_get` (MAIL-41)
- [ ] 5. `accounts:create` -> `accounts_create` (MAIL-41)
- [ ] 6. `accounts:update` -> `accounts_update` (MAIL-41)
- [ ] 7. `accounts:delete` -> `accounts_delete` (MAIL-41)
- [x] 8. `folders:list` -> `folders_list` (MAIL-65)
- [x] 9. `folders:count-messages` -> `folders_count_messages` (MAIL-65)
- [x] 10. `folders:rename` -> `folders_rename` (MAIL-65; display name only, IMAP stays read-only)
- [x] 11. `folders:delete` -> `folders_delete` (MAIL-65)
- [x] 12. `messages:list-by-folder` -> `messages_list` (MAIL-65; paginated, see "Pagination contract")
- [x] 13. `messages:get` -> `messages_get` (MAIL-65)
- [x] 14. `messages:get-content` -> `messages_get_content` (MAIL-66)
- [x] 15. `messages:get-attachment` -> `messages_get_attachment` (MAIL-78; by attachment index, not by file name)
- [x] 16. `messages:delete` -> `messages_delete` (MAIL-65)
- [x] 17. `messages:delete-folder` -> `messages_delete_folder` (MAIL-65)
- [x] 18. `search:query` -> `search_query` (MAIL-65; paginated, offset cursor)
- [x] 19. `sync:start` -> `sync_start` (MAIL-66)
- [x] 20. `sync:cancel` -> `sync_cancel` (MAIL-66)
- [ ] 21. `credentials:is-encrypted` -> `vault_status` (`archive.encrypted`) (MAIL-41)
- [ ] 22. `credentials:unlock` -> `vault_unlock` and `archive_open` (MAIL-41)
- [ ] 23. `credentials:set-master` -> MAIL-25 (enable encryption)
- [ ] 24. `credentials:change-master` -> `vault_change_password` (MAIL-41)
- [ ] 25. `credentials:remove-master` -> MAIL-25 (disable encryption)
- [ ] 26. `archive:stats` -> `archive_stats` (MAIL-41)
- [ ] 27. `archive:integrity-check` -> `archive_integrity` (MAIL-41)
- [ ] 28. `archive:vacuum` -> `archive_vacuum` (MAIL-41)
- [x] 29. `archive:rebuild-fts` -> `archive_rebuild_fts` (MAIL-66)
- [ ] 30. `settings:get` -> `settings_get` (MAIL-41)
- [ ] 31. `settings:set` -> `settings_set` (MAIL-41)
- [ ] 32. `app:quit` -> MAIL-42 (window close; `RunEvent::Exit` locks)
- [ ] 33. `app:open-external` -> MAIL-45
- [x] 34. `app:read-guide` -> bundled guide assets, no command (MAIL-44)
- [ ] 35. `app:open-attachment` -> MAIL-45
- [ ] 36. `app:save-attachment` -> MAIL-45
- [ ] 37. `preview:open-window` -> MAIL-45
- [ ] 38. `preview:close-all-windows` -> MAIL-45
- [ ] 39. event `error:show` -> superseded by typed `IpcError` results (MAIL-42 renders them)
- [x] 40. event `sync:progress` -> `SyncProgressEvent` (MAIL-66)
- [x] 41. event `sync:status` -> `SyncProgressEvent` (MAIL-66; `Finished` carries the status)

New commands without a legacy channel: `archive_create`, `archive_open`, `vault_lock`,
`providers_resolve`, `accounts_authorize_oauth`.

## Error codes

`IpcError` serializes as `{ code: "<Variant>" }`, plus the typed fields listed here.

| Code | Produced from |
|---|---|
| `VaultLocked` | `CoreError::VaultLocked` |
| `CredentialRequired` | `CoreError::CredentialRequired` |
| `InvalidAttachmentName` | `CoreError::InvalidAttachmentName` |
| `NoArchiveOpen` | `CoreError::NoArchiveOpen` |
| `InvalidInput { field }` | `CoreError::InvalidInput(field)`; `VaultError::EmptyPassword` gives `Password`; `VaultError::MalformedRecoveryCode` gives `RecoveryCode` |
| `InvalidCredentials` | `VaultError::InvalidCredentials` |
| `NotEncrypted` | `VaultError::NotEncrypted` |
| `UnknownProvider` | `CoreError::UnknownProvider` |
| `AccountNotFound` | `CoreError::AccountNotFound` |
| `ArchiveUnavailable` | `StoreError::ArchiveUnavailable` |
| `ArchiveNotEmpty` | `StoreError::VaultExists`, `StoreError::CatalogExists`, `CoreError::ArchiveNotEmpty` |
| `EncryptionDowngradeBlocked` | `CoreError::EncryptionDowngradeBlocked`: the header of an archive this computer knows as encrypted says plaintext (see `vault-session.md`, "Mode pinning") |
| `KnownArchivesUnavailable` | `CoreError::KnownArchivesUnavailable`: the record of known encrypted archives is unreadable, corrupt, of an unsupported version or cannot be written. The core error carries the cause (`RecordFailure`); the IPC code does not |
| `ArchiveNotFound` | `StoreError::VaultMissing`, `StoreError::CatalogMissing` |
| `ArchiveInUse { holder, stale }` | `StoreError::ArchiveInUse` |
| `ArchiveLockLost` | `StoreError::ArchiveLockLost` |
| `ArchiveTooNew` | `StoreError::CatalogTooNew`, `VaultError::UnsupportedVersion` |
| `ArchiveCorrupt` | `StoreError::DigestMismatch`, `UnexpectedEntry`, `CatalogKeyRejected`, `CatalogUnencrypted`, `Tombstones`; `VaultError::MalformedHeader`, `KdfParamsOutOfBounds`, `BlobCorrupted`, `BlobTruncated`, `UnsupportedBlobVersion`, `BlobTooLarge` |
| `VaultUnavailable` | `VaultError::RandomUnavailable`, `VaultError::KeyDerivation`, `VaultError::EncryptionFailed` |
| `StorageFailed` | every other `StoreError`, including future variants; `VaultError::HeaderSerialization` |
| `TempStorageFailed` | `CoreError::TempStorage` |
| `FolderNotFound` | `CoreError::FolderNotFound` |
| `MessageNotFound` | `CoreError::MessageNotFound` |
| `SessionUnavailable` | a poisoned session mutex, a failed `spawn_blocking` join |
| `MessageUnparsable` | `CoreError::MessageUnparsable` |
| `AttachmentNotFound` | `CoreError::AttachmentNotFound` |
| `AttachmentTooLarge` | `CoreError::AttachmentTooLarge` |
| `ReauthorizationRequired` | `CoreError::ReauthorizationRequired`: no stored token record, no refresh token, or the provider rejected the refresh token (`invalid_grant`) |
| `OAuthFailed` | every `CoreError::OAuth` not listed below, including `TokenEndpointTimeout` and `BrowserLaunchFailed` |
| `OAuthCancelled` | `OAuthError::AccessDenied`, `OAuthError::CallbackTimeout` |
| `OAuthOffline` | `OAuthError::TokenEndpointUnreachable` |
| `OAuthNotConfigured` | `OAuthError::ClientNotConfigured` |
| `OAuthRefreshTokenMissing` | `CoreError::OAuthRefreshTokenMissing` |
| `OAuthIdentityRejected` | `CoreError::OAuthIdentityRejected` |
| `SyncAlreadyRunning` | `CoreError::SyncAlreadyRunning` |
| `SyncInProgress` | `CoreError::SyncInProgress` (destructive operation while a sync runs) |
| `ImapConnectionFailed` | `ImapFailure::Connection` |
| `ImapTlsFailed` | `ImapFailure::Tls` |
| `ImapAuthenticationFailed` | `ImapFailure::Authentication`, also for an OAuth bearer token that IMAP rejects |
| `ImapTimeout` | `ImapFailure::Timeout` |
| `ImapProtocolError` | `ImapFailure::Protocol` |
| `SyncInternal` | `ImapFailure::Internal`, for example a panic of the sync thread |

- `StoreError::Vault` and `CoreError::Vault` map through the `VaultError` rows.
- `InvalidInput.field` serializes as the PascalCase variant name, for example
  `{ code: "InvalidInput", field: "Email" }`. The closed set is `Root`, `Credential`,
  `Password`, `RecoveryCode`, `Email`, `ProviderId`, `DisplayName`, `Username`, `Server`,
  `Host`, `Port`, `AuthMethod`, `SettingValue`, `Takeover`, `PageLimit`, `Cursor`,
  `FolderName`, `Query`. Later tasks append variants.
- `FolderName` fires on `folders_rename` when a non-blank name, after trimming, is longer than
  255 bytes or contains a control character. A missing or blank name is not an error: it
  clears the display label.
- `Query` fires on `search_query` when the query is longer than 1 024 bytes. A query that is only
  operators or punctuation is not an error: it returns an empty page.
- `ArchiveInUse.holder` is `{ deviceId: string | null, pid: number | null, heartbeatAtMs:
  number, readable: boolean }`. `deviceId` is hex. `stale` tells the UI whether a takeover
  can be offered (`archive_open` with `confirmTakeover`).
- No variant carries text from an error source. A test serializes every variant and asserts
  that the JSON holds only the documented keys.
- Argument deserialization failures (unknown enum tag, wrong type) are rejected by Tauri
  before the command runs and arrive as an untyped string (see "Errors").

## Pagination contract

MAIL-41 lists are unpaginated: providers are static and accounts are few. MAIL-65 implements
this contract for catalog lists. MAIL-41 ships only the shared pieces.

- **Core** (`mailstore_core`): `DEFAULT_PAGE_LIMIT = 50`, `MAX_PAGE_LIMIT = 200` (equal to
  the store search maximum), `PageRequest<K> { after: K | null, limit: number | null }`,
  `Page<T, K> { items: T[], next: K | null }` and `page_limit(requested)`. `page_limit`
  returns 50 for `None` and fails with `InvalidInput { field: "PageLimit" }` for 0 or above 200.
- **IPC** (`ipc/paging.rs`): the same two generic types, camelCase, with a `From` conversion
  to and from the core types. `next` is `null` on the last page.
- **Cursor shape**: a typed object per list, never an opaque string.
  - Keyset lists use the sort key of the last returned row. Messages by folder use
    `{ sentAt: number | null, id: number }`. The store takes the folder's message ids from
    `placements_by_folder`, applies the cursor filter, and sorts the result by
    `sent_at IS NULL, sent_at DESC, id DESC`: dated messages first, newest first, then
    undated messages by descending `id`. The sort is not served by `messages_by_sent_at`, so
    the cost of a page is proportional to the folder size.
  - Ranked search uses `{ offset: number }`. An offset above 10 000 fails with
    `InvalidInput { field: "Cursor" }`. The store search is offset-based. `next` is withheld
    when the offset after the page would exceed 10 000, so the UI never receives a cursor it
    cannot send back.
- **`next`**: the cursor for the following page, `null` on the last page. Fetch `limit + 1`
  rows; `next` is set only when the extra row exists (and, for search, the offset cap allows
  it). For messages by folder it is the key `{ sentAt, id }` of the last returned item. For
  search it is `{ offset: consumed }`, the offset after the returned page.
- **Trust**: cursors are not signed. They carry only sort keys of data the renderer has
  already seen, and core validates their range and type. This is not a security boundary.

## Async commands and the session mutex

- Every data command is `async` and runs its work through `blocking`
  (`tauri::async_runtime::spawn_blocking`) with clones of the `Arc`s taken from Tauri
  `State`. No blocking work runs on the main thread. `vault_status` is `async` too: it
  takes the session mutex, which a data command can hold for minutes. The provider
  commands are synchronous because they do no I/O and take no lock.
- `vault_change_password` checks the session first (`VaultLocked`, `NoArchiveOpen`,
  `NotEncrypted`) under a short guard, then parses the secrets and calibrates Argon2id
  outside the mutex, then takes the guard again for the change itself.
- `archive_create` and `archive_open` resolve the root before any other file work. The
  raw input must be a drive-letter (or Unix) absolute path: UNC and device paths
  (`\\host\share`, `\\?\`, `\\.\`), control characters and path segments that end with
  `.` or a space are `InvalidInput { field: "Root" }`. The root is then canonicalized
  and the verbatim prefix is dropped (`\\?\C:\x` becomes `C:\x`, `\\?\UNC\host\share\x`
  becomes `\\host\share\x`). The session remembers this resolved form.
- `vault_unlock` reopens the remembered root as `RootSource::Resolved`: it skips the
  raw-input rules and is only canonicalized and normalized again. A user-picked mapped
  drive therefore opens, and unlocks again after every lock or idle timeout, even though
  its resolved form is a UNC path that the raw-input rules reject.
- `archive_create`, `archive_open` and `vault_unlock` take `State<AppState>` and pass its
  `known_archives` to the core. A plaintext header of an archive recorded as encrypted
  fails with `EncryptionDowngradeBlocked`: the core checks before it takes the archive lock,
  checks again under the lock, and records the pin only after the unlock and the catalog
  open (create: after the header and the catalog are written). See `vault-session.md`,
  "Mode pinning".
- `archive_open` resolves the root before it locks the session, and the pending takeover
  is noted and matched on the resolved root. Two spellings of the same folder (for
  example one with a `..` segment) therefore bind to the same takeover. An
  invalid root fails before the open archive is locked.
- `with_archive` locks the session mutex, asks the session for `archive()` (which fails with
  `VaultLocked` while locked) and runs the closure with that access. The mutex is held for
  the whole call, VACUUM included.
- `vault_lock` takes the same mutex, so it always waits for an in-flight data call. Keys
  outlive the session state only inside a running sync (see "Sync leases").
- A poisoned mutex or a failed join maps to `SessionUnavailable`.
- `archive_create` and `archive_open` do the slow file work outside the mutex (a prepare
  phase) and take it only to begin the open and to install the prepared archive.
- `accounts_authorize_oauth` takes the mutex only to validate the request and to save the
  result. The browser round trip and the identity check run outside it. If the vault locks
  in between, the save fails with `VaultLocked` and the tokens are dropped.

## Sync leases

A sync never holds the session mutex for its whole run.

- `sync_start` takes the mutex once. `begin_sync` checks that the account exists and has no
  running sync, then returns a `SyncLease`. The lease carries a clone of the unlocked vault,
  the archive root, the shared archive lock, the cancellation token and a gate with the
  state `Live` or `Revoked`. A second `begin_sync` for the same account fails with
  `SyncAlreadyRunning`. Different accounts sync in parallel, one lease each.
- The sync thread writes through the lease. Each write takes the gate, fails with
  `VaultLocked` when the lease is `Revoked`, and checks that the archive lock is still held.
- `end_sync` removes the lease by id, so a late call from an old lease is a no-op after a
  lock and a new unlock. It runs before `Finished` is emitted, and also when the thread
  panics.
- `sync_cancel` cancels the lease of one account. It stops at the next cancellation point
  and commits the open batch first.
- Locking the vault (`vault_lock`, idle timeout, exit, a new archive open) revokes every
  lease first: it cancels the token, takes the gate and sets it `Revoked`, and only then
  releases the archive lock. The sync ends with `Cancelled { reason: "VaultLocked" }`.
- The gate is held while a message is archived, attachment text extraction included, so a
  lock can wait for the bounded extraction of one message (see `parse.md`, "`MimeAnalyzer`").
- Lock order: the session mutex, then a gate. Never a gate, then the session mutex.
- Destructive operations fail with `SyncInProgress` while a sync runs. `accounts_delete`,
  `folders_delete` and `messages_delete_folder` are refused only when the account that owns
  the target is syncing. `archive_rebuild_fts` and `archive_vacuum` are refused while any
  account syncs. `messages_delete` is not guarded.
- Relaxed key lifetime. After a lock the sync thread still holds the subkeys and a keyed
  catalog connection until it unwinds. It cannot write, because its lease is revoked, and
  its IMAP future is dropped at the next cancellation point, so the window is short.
