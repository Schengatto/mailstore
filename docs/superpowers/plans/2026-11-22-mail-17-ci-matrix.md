# MAIL-17 CI Matrix Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One GitHub Actions workflow that runs every repository check plus a `tauri build` smoke on `windows-latest`, `ubuntu-22.04` and `macos-latest`, with cargo and pnpm caching.

**Architecture:** Toolchains are pinned in the repository (`rust-toolchain.toml`, `.nvmrc`, `packageManager`) so CI and local machines resolve the same versions. A single `ci.yml` job runs on a three-OS matrix and executes exactly the commands in `CLAUDE.md` § Checks, then the Tauri smoke build; the macOS leg also checks the shared crates for the iOS target.

**Tech Stack:** GitHub Actions, rustup toolchain file, pnpm 12, Node 24.15, Tauri CLI 2.12.

**Spec:** `docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md` §5.2; task MAIL-17 and its follow-up comment.

## Global Constraints

- Matrix: `windows-latest`, `ubuntu-22.04`, `macos-latest` (spec §5.2), `fail-fast: false`.
- Checks run from the repository root, exactly as in `CLAUDE.md` § Checks: `cargo fmt --check`, `cargo lint`, `cargo guard`, `cargo test --workspace`, `pnpm lint`, `pnpm typecheck`, `pnpm format:check`, `pnpm spell`, `pnpm --filter @mailstore/ui exec vitest run`.
- Smoke: `pnpm tauri build --ci --no-bundle` from the repository root (Tauri runs `beforeBuildCommand` `pnpm --filter @mailstore/ui build` in the invocation directory).
- macOS is a CI runner only, not a release target (spec §2 non-goals). No bundle on any runner here; bundles belong to the release workflow.
- Rust 1.99.1 with `clippy`, `rustfmt`, target `aarch64-apple-ios`. Node 24.15. pnpm from `packageManager` (`pnpm@12.18.0`).
- Ubuntu apt packages: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`.
- iOS check (macOS leg only): `cargo check --workspace --exclude mailstore-app --target aarch64-apple-ios`.
- Workflow permissions `contents: read`. Triggers: `push` on `main`, `pull_request`. Concurrency group per ref, cancel in progress.
- No code comments in any file (`docs/architecture/clean-code.md`); YAML included.
- `pnpm spell` scans the whole repository with `--dot`: every new word in `.github/`, `rust-toolchain.toml` and `.nvmrc` must pass or go into `cspell-words.txt` (sorted, one per line).

## Review Focus

- Windows checkout line endings: `.gitattributes` sets `eol=lf`; `cargo fmt --check` and Prettier must not see CRLF. Verified by the Windows leg passing `cargo fmt --check` and `pnpm format:check`.
- `actions-rust-lang/setup-rust-toolchain` defaults `RUSTFLAGS=-D warnings`, which changes the cache key and fails on dependency warnings: set `rustflags: ''`; `cargo lint` already denies warnings in workspace code.
- Ubuntu without the apt step fails `cargo lint` on `mailstore-app` (webkit2gtk-4.1 missing): apt step must precede every cargo step.
- `pnpm install --frozen-lockfile` must succeed on all three OS; a lockfile drift fails CI instead of silently resolving.
- Version single source: after dropping `version` from `tauri.conf.json` the smoke build must still produce `0.1.0` from `Cargo.toml`.

---

### Task 1: Toolchain pins and Tauri bundle config

**Files:**
- Create: `rust-toolchain.toml`
- Create: `.nvmrc`
- Modify: `app/src-tauri/tauri.conf.json` (drop top-level `"version"`; `bundle.targets`)
- Modify: `cspell-words.txt` (only if `pnpm spell` flags new words)

**Interfaces:**
- Produces: `rust-toolchain.toml` and `.nvmrc` that Task 2 reads through the setup actions.

- [ ] **Step 1: Write `rust-toolchain.toml`**

```toml
[toolchain]
channel = "1.99.1"
components = ["clippy", "rustfmt"]
targets = ["aarch64-apple-ios"]
```

- [ ] **Step 2: Write `.nvmrc`** with the single line `24.15`.

- [ ] **Step 3: Edit `app/src-tauri/tauri.conf.json`**: remove `"version": "0.1.0"`; set `"bundle.targets"` to `["nsis", "appimage", "deb"]`.

- [ ] **Step 4: Verify locally (Windows)**

Run: `rustup show active-toolchain` → `1.99.1-...` (overridden by `rust-toolchain.toml`).
Run: `pnpm tauri build --ci --no-bundle` from the worktree root → exit 0, binary `target/release/mailstore-app.exe` built.
Run: `pnpm spell` → exit 0.

- [ ] **Step 5: Commit**

```bash
git add rust-toolchain.toml .nvmrc app/src-tauri/tauri.conf.json cspell-words.txt
git commit -m "build: pin rust and node toolchains, single version source for tauri"
```

### Task 2: CI workflow, green on three runners

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `cspell-words.txt` (words the workflow introduces)

**Interfaces:**
- Consumes: `rust-toolchain.toml`, `.nvmrc` from Task 1; root `package.json` `packageManager`.
- Produces: workflow `CI`, job `checks (<os>)`; the three check names are what branch protection on `main` will require.

- [ ] **Step 1: Write `.github/workflows/ci.yml`**

Workflow `name: CI`; one job `checks`, `name: checks (${{ matrix.os }})`, matrix from Global Constraints. Steps, in order:
1. `actions/checkout@v4`.
2. Ubuntu only (`if: runner.os == 'Linux'`): `sudo apt-get update` then `sudo apt-get install -y` the apt packages.
3. `actions-rust-lang/setup-rust-toolchain@v1` with `rustflags: ''` (reads `rust-toolchain.toml`, caches cargo).
4. `pnpm/action-setup@v4` (no `version`: reads `packageManager`).
5. `actions/setup-node@v4` with `node-version-file: .nvmrc`, `cache: pnpm`.
6. `pnpm install --frozen-lockfile`.
7. One step per check from Global Constraints, in that order, each with a readable `name`.
8. `pnpm tauri build --ci --no-bundle`.
9. macOS only (`if: runner.os == 'macOS'`): the iOS check.

- [ ] **Step 2: Spell check**

Run: `pnpm spell` → exit 0 (add flagged words to `cspell-words.txt`, keep sorted).

- [ ] **Step 3: Commit and push the branch**

```bash
git add .github/workflows/ci.yml cspell-words.txt
git commit -m "ci: add checks workflow on windows, ubuntu and macos"
git push -u origin feat/mail-17-ci
```

- [ ] **Step 4: Open the PR and watch the run**

Run (Git Bash): `"/c/Program Files/GitHub CLI/gh.exe" pr create --base main --head feat/mail-17-ci --title "ci: checks workflow on windows, ubuntu and macos (MAIL-17)" --body "<summary>"`.
Run: `"/c/Program Files/GitHub CLI/gh.exe" pr checks --watch` → `checks (windows-latest)`, `checks (ubuntu-22.04)`, `checks (macos-latest)` all `pass`.

- [ ] **Step 5: Fix rounds**

On any red leg: read only the failing step log (`gh run view <id> --log-failed`), fix at the narrowest layer, commit, push, watch again. Repeat until all three legs pass on the same head commit.
