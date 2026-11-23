# IPC contract

How the Rust backend and the React UI agree on commands, events and errors. The contract
lives in `app/src-tauri/src/ipc/` and is turned into the generated TypeScript file
`app/ui/src/bindings.ts` by `tauri-specta`. Never edit `bindings.ts` by hand. Where this text
and the code disagree, the code is the source of truth; report the difference.

## Layout

| File | Role |
|---|---|
| `ipc/mod.rs` | `contract_builder()` lists every command and event. `bindings_builder()` instantiates it for `Wry`. Errors use `ErrorHandlingMode::Result`. |
| `ipc/commands.rs` | The command functions. |
| `ipc/error.rs` | `IpcError`, the only error type a command returns. |
| `ipc/bindings.rs` | Renders and writes `bindings.ts` (`BINDINGS_RELATIVE_PATH`). |
| `ipc/tests.rs` | Contract tests, including the staleness test. |

## Add a command

1. Write the function in `ipc/commands.rs` with `#[tauri::command]` and `#[specta::specta]`.
   It returns `Result<T, IpcError>`.
2. Add it to the `collect_commands!` list in `contract_builder()`.
3. Run `cargo bindings` (alias of the `export_bindings` example). It rewrites `bindings.ts`.
4. Commit `bindings.ts` together with the Rust change.

The UI calls `commands.<camelCaseName>()` from `app/ui/src/bindings.ts`.

## Events

Add an event type that derives `tauri_specta::Event` to the `collect_events!` list in
`contract_builder()`, then run `cargo bindings`.

## Errors

- `IpcError` variants are unit variants with no payload.
- The enum uses `#[serde(tag = "code")]`, so the UI receives `{ code: "VaultLocked" }`.
- `From<CoreError>` maps core errors to a code. Messages and details never cross the boundary.
- The UI maps each code to a translated message.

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
