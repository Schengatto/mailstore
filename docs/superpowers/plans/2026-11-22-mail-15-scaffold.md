# MAIL-15 Scaffold Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Create the Cargo + pnpm monorepo of spec §5.1 so that `cargo build --workspace`, `pnpm -C app/ui build` and `cargo tauri dev` work on Windows.

**Architecture:** A virtual Cargo workspace holds six empty feature crates under `crates/` and the Tauri 2 shell `app/src-tauri`, which depends only on `mailstore-core`. The React UI in `app/ui` is a pnpm workspace package built by Vite; the shell loads it from the Vite dev server in development and from `app/ui/dist` in release. OS-specific code sits behind the `PlatformServices` trait in the shell; this task ships the Windows stub only.

**Tech Stack:** Rust 1.99 (edition 2024), Tauri 2 (tauri-cli 2.12.4), Node 24, pnpm 12, Vite, React, TypeScript, Vitest, Testing Library.

**Spec:** `docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md` (§5.1, §5.3) and `docs/architecture/clean-code.md`. Board task: MAIL-15.

## Global Constraints

- `mailstore-*` crates have no dependency on Tauri and compile for every target.
- Platform-specific code lives only in `app/src-tauri/src/platform/{windows,linux,ios}.rs` behind `PlatformServices`.
- Dependency direction: `app/src-tauri` → `mailstore-core` → feature crates → `mailstore-vault`. No sideways feature-crate dependencies.
- English only: identifiers, file names, docs, commit messages.
- No code comments in production code (generated template comments included). No commented-out code, no TODOs.
- No `unwrap()` / `expect()` in production code (MAIL-16 will forbid them with clippy).
- No literal user-facing strings in React components.
- TypeScript formatting: `semi: false`, `singleQuote: true`, `tabWidth: 2`, `trailingComma: "all"`, `printWidth: 100`.
- Thresholds (file 180 lines, function 40, complexity 10, nesting 3, params 4) already apply to the code written here, even before MAIL-16 enforces them.
- Use latest stable versions at install time; commit `Cargo.lock` and `pnpm-lock.yaml`.

## Review Focus

1. Clean clone without `app/ui/dist`: `cargo build --workspace` must still succeed (debug build uses `devUrl`, no embedded assets). Verified in Task 3 Step 6.
2. Port 5173 already taken: Vite must fail fast (`strictPort: true`) instead of moving to another port the shell does not load. Verified in Task 2 Step 3 config and Task 3 Step 7.
3. Invocation directory: `cargo tauri dev` from `app/` and `pnpm tauri dev` from the repo root must both start the UI dev server and open the window. Verified in Task 3 Step 7.
4. Template leftovers: generated files carry comments (`main.rs` "DO NOT REMOVE"), a `greet` demo command, Vite demo assets and CSS. None may survive. Verified by the grep in Task 3 Step 8.
5. Hidden Tauri coupling: a feature crate or core gaining Tauri transitively. Verified by `cargo tree -i tauri` in Task 3 Step 6.

---

### Task 1: Cargo workspace and feature crates

**Files:**
- Create: `Cargo.toml`
- Create: `crates/mailstore-vault/Cargo.toml`, `crates/mailstore-vault/src/lib.rs`
- Create: same pair for `mailstore-store`, `mailstore-imap`, `mailstore-providers`, `mailstore-parse`, `mailstore-core`

**Interfaces:**
- Produces: workspace with `[workspace.package]` (`version = "0.1.0"`, `edition = "2024"`, `rust-version = "1.99"`, `publish = false`), `resolver = "3"`, `members = ["crates/*", "app/src-tauri"]`. Crates inherit with `version.workspace = true` etc. Library crate names `mailstore_vault`, `mailstore_store`, `mailstore_imap`, `mailstore_providers`, `mailstore_parse`, `mailstore_core`.

- [ ] **Step 1: Write root `Cargo.toml`** as a virtual manifest with the values above. Until Task 3 creates `app/src-tauri`, keep members to `["crates/*"]`; Task 3 adds `app/src-tauri`.
- [ ] **Step 2: Create the six crates** with `Cargo.toml` (name, inherited package fields, no dependencies) and an empty `src/lib.rs`.
- [ ] **Step 3: Build**

Run: `cargo build --workspace`
Expected: `Finished` with six `Compiling mailstore-*` lines, no warnings. `Cargo.lock` created.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml Cargo.lock crates
git commit -m "build: add Cargo workspace with empty feature crates"
```

### Task 2: pnpm workspace and React UI

**Files:**
- Create: `package.json`, `pnpm-workspace.yaml`, `.prettierrc.json`
- Create: `app/ui/package.json`, `app/ui/index.html`, `app/ui/vite.config.ts`, `app/ui/tsconfig.json`, `app/ui/src/main.tsx`, `app/ui/src/App.tsx`, `app/ui/src/vite-env.d.ts`
- Test: `app/ui/src/App.test.tsx`

**Interfaces:**
- Produces: `app/ui` package `@mailstore/ui` with scripts `dev` (Vite on `127.0.0.1:5173`, `strictPort: true`), `build` (`tsc --noEmit && vite build`, output `app/ui/dist`), `test` (`vitest run`). Root `package.json`: `"private": true`, `"packageManager": "pnpm@12.18.0"`, devDependency `@tauri-apps/cli` `^2.12.4`, script `"tauri": "tauri"`. `pnpm-workspace.yaml` packages `["app/ui"]`; approve the esbuild build script there if pnpm requires it.
- Produces: `App` default export rendering an empty `<main />`.

- [ ] **Step 1: Create the root files and `app/ui/package.json`**, then install: `pnpm add react react-dom` and `pnpm add -D typescript vite @vitejs/plugin-react @types/react @types/react-dom vitest jsdom @testing-library/react` in `app/ui`; `pnpm add -D -w @tauri-apps/cli@^2.12.4` at the root. Prettier config values from Global Constraints.
- [ ] **Step 2: Write the failing test** `app/ui/src/App.test.tsx`

```tsx
import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import App from './App'

describe('App', () => {
  it('renders an empty main landmark', () => {
    render(<App />)
    expect(screen.getByRole('main')).toBeEmptyDOMElement()
  })
})
```

`toBeEmptyDOMElement` needs `@testing-library/jest-dom`: add it with a `vitest.setup.ts` referenced from `vite.config.ts` (`test: { environment: 'jsdom', setupFiles: ['./vitest.setup.ts'] }`).

- [ ] **Step 3: Run it to verify it fails**

Run: `pnpm -C app/ui test`
Expected: FAIL, cannot resolve `./App`.

- [ ] **Step 4: Implement** `index.html` (`<div id="root">`, title `MailStore`), `main.tsx` (`createRoot` + `StrictMode`; a missing root element throws an `Error`, no non-null assertion), `App.tsx` (`export default function App()` returning `<main />`), `vite.config.ts` (react plugin, server host `127.0.0.1`, port `5173`, `strictPort: true`, `clearScreen: false`, test block from Step 2), strict `tsconfig.json`. No CSS, no demo assets.
- [ ] **Step 5: Run test and build**

Run: `pnpm -C app/ui test` then `pnpm -C app/ui build`
Expected: 1 test passed; build writes `app/ui/dist/index.html`.

- [ ] **Step 6: Commit**

```bash
git add package.json pnpm-workspace.yaml pnpm-lock.yaml .prettierrc.json app/ui
git commit -m "build: add pnpm workspace and empty React UI"
```

### Task 3: Tauri 2 shell and PlatformServices

**Files:**
- Create (via `cargo tauri init --ci`, run in `app/`): `app/src-tauri/Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/default.json`, `icons/*`, `.gitignore`, `src/main.rs`, `src/lib.rs`
- Create: `app/src-tauri/src/platform/mod.rs`, `app/src-tauri/src/platform/windows.rs`
- Modify: root `Cargo.toml` members (add `app/src-tauri`)

**Interfaces:**
- Consumes: `mailstore_core` (Task 1), `app/ui` scripts and port 5173 (Task 2).
- Produces: package `mailstore-app`, `[lib] name = "mailstore_app_lib"`, `crate-type = ["staticlib", "cdylib", "rlib"]`; `pub fn run()` annotated `#[cfg_attr(mobile, tauri::mobile_entry_point)]`; `pub mod platform`.
- Produces: `pub trait PlatformServices { fn app_data_dir(&self) -> &Path; }` in `platform/mod.rs`; `#[cfg(target_os = "windows")] mod windows;` re-exporting `pub struct WindowsPlatform` with `pub fn new(app_data_dir: PathBuf) -> Self`.

- [ ] **Step 1: Generate the shell** in `app/` with `cargo tauri init --ci` passing app name `MailStore`, window title `MailStore`, frontend dist `../ui/dist`, dev URL `http://127.0.0.1:5173`, before-dev `pnpm -C ui dev`, before-build `pnpm -C ui build`. Then set in `tauri.conf.json`: `identifier` `com.schengatto.mailstore`, `productName` `MailStore`, window 1200×800. Check where Tauri runs the before-commands from and fix the `-C` path so Step 7 works from both invocation directories.
- [ ] **Step 2: Clean the template.** Package name `mailstore-app`, fields inherited from the workspace, dependency `mailstore-core = { path = "../../crates/mailstore-core" }`; remove the `greet` command, `tauri-plugin-opener` / `serde_json` if unused, every comment. `run()` must not call `expect`: on `Err` print the error with `eprintln!` and `std::process::exit(1)`. `main.rs` keeps `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` without its comment and calls `mailstore_app_lib::run()`. Add `app/src-tauri` to the workspace members.
- [ ] **Step 3: Write the failing test** in `platform/windows.rs`

```rust
#[cfg(test)]
mod tests {
    use super::WindowsPlatform;
    use crate::platform::PlatformServices;
    use std::path::{Path, PathBuf};

    #[test]
    fn app_data_dir_returns_the_directory_given_at_construction() {
        let platform = WindowsPlatform::new(PathBuf::from(r"C:\Users\someone\AppData\Roaming\MailStore"));
        assert_eq!(platform.app_data_dir(), Path::new(r"C:\Users\someone\AppData\Roaming\MailStore"));
    }
}
```

- [ ] **Step 4: Run it to verify it fails**

Run: `cargo test -p mailstore-app`
Expected: FAIL to compile, `WindowsPlatform` / `PlatformServices` not found.

- [ ] **Step 5: Implement** the trait in `platform/mod.rs` and `WindowsPlatform` in `platform/windows.rs` per the Interfaces block; `lib.rs` declares `pub mod platform;`.
- [ ] **Step 6: Verify build, test and isolation**

Run: `cargo test -p mailstore-app`
Expected: 1 passed.

Run: `cargo build --workspace` (with `app/ui/dist` deleted first)
Expected: `Finished`, no warnings.

Run: `cargo tree --workspace -i tauri -e normal --depth 1`
Expected: `tauri` with exactly one dependent, `mailstore-app`.

- [ ] **Step 7: Verify the window.** Run `cargo tauri dev` from `app/` in the background; within 3 minutes a process with main window title `MailStore` exists (`Get-Process | Where-Object MainWindowTitle -eq 'MailStore'`). Stop it, repeat with `pnpm tauri dev` from the repo root. Then occupy port 5173 and confirm `pnpm -C app/ui dev` exits with a port-in-use error.
- [ ] **Step 8: Verify no comments or leftovers**

Run: `git grep -nE "//|/\*|greet" -- crates app/src-tauri/src app/ui/src app/ui/*.ts app/ui/index.html`
Expected: no matches.

- [ ] **Step 9: Commit**

```bash
git add Cargo.toml Cargo.lock app/src-tauri
git commit -m "feat: add Tauri 2 shell with PlatformServices Windows stub"
```
