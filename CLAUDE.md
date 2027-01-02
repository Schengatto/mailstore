# CLAUDE.md

Guide for coding agents working in this repository. It holds only what applies to every
session.

## Where the rest lives

- **Board**: Workspace project `MAIL` (milestones M1 Windows, M2 Linux, M3 iOS). Task
  history and decisions are in task descriptions and comments.
- **Memory**: Archivist, project `mailstore`. Search before non-trivial work.
- **Design**: `docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md`.
- **Sync engine**: `docs/architecture/sync-engine.md`.
- **Coding standard**: `docs/architecture/clean-code.md`. It is binding.
- **Vault format**: `docs/architecture/vault-format.md`.
- **Blob format**: `docs/architecture/blob-format.md`.
- **Vault session**: `docs/architecture/vault-session.md`.
- **Catalog**: `docs/architecture/catalog.md`.
- **IMAP session**: `docs/architecture/imap-session.md`.
- **Provider catalog**: `docs/architecture/provider-catalog.md`.
- **Parse**: `docs/architecture/parse.md`.
- **OAuth**: `docs/architecture/oauth.md`.
- **Legacy reader**: `docs/architecture/legacy-reader.md`.
- **Legacy app**: `Schengatto/mailstore-linux` (Electron). Read it for behaviour to port;
  never copy its Italian identifiers or comments.

## Invariants

- The IMAP layer never mutates server state: only EXAMINE and `BODY.PEEK[]` fetches.
- In encrypted mode no plaintext reaches the archive media.
- While the vault is locked, every data command fails with `VaultLocked`.
- Business logic is shared by every target; only `PlatformServices` implementations differ.
- English only; no code comments except the two exceptions in the coding standard.

## Stack

Rust (Cargo workspace), Tauri 2, React + TypeScript (pnpm), SQLCipher via rusqlite,
RustCrypto primitives, async-imap on tokio.

## Checks

Run from the repository root; all must exit 0 before integrating.

- `cargo fmt --check`
- `cargo lint`
- `cargo guard`
- `cargo test --workspace`
- `pnpm lint`
- `pnpm typecheck`
- `pnpm format:check`
- `pnpm spell`
- `pnpm --filter @mailstore/ui exec vitest run`
