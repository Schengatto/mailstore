# MAIL-16 Clean-Code Enforcement Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every rule of `docs/architecture/clean-code.md` is enforced by a command CI can call, and each rule is proven by a deliberately failing fixture.

**Architecture:** TypeScript rules live in ESLint (thresholds from `app/ui/eslint.clean-code.json`, a local `no-comments` rule, a `no-restricted-syntax` ban on literal UI strings), Prettier and cspell, all tested with vitest in `app/ui/lint/`. Rust rules live in `clippy.toml` + `[workspace.lints]`, and in a source guard written as a workspace `xtask` crate (comments via `ra-ap-rustc_lexer`, file length, threshold mirroring, `[lints] workspace = true` in every member). Cargo aliases `cargo lint` and `cargo guard` and package scripts are the CI entry points.

**Tech Stack:** ESLint 10.15, typescript-eslint 8.73, TypeScript ~6.0.3, Prettier 3.10, cspell 10.5 + cspell-lib, vitest 5; Rust 1.99 / edition 2024, clippy, `ra-ap-rustc_lexer` 0.186, `toml` 1.2, `serde_json` 1, `thiserror` 2.

**Spec:** `docs/architecture/clean-code.md` (binding standard), `docs/superpowers/specs/2026-11-22-rust-tauri-port-design.md` §5.2–5.3, task MAIL-16 and its review comment.

## Global Constraints

- Thresholds: file 180 code lines (no blanks, no comments), function 40 lines, complexity 10, nesting 3, parameters 4.
- No comments anywhere in code, tests included: `//`, `/* */`, `///`, `//!`, `/** */`, `eslint-disable` directives. Only paths in an explicit allowlist (empty today) may hold comments.
- No `unwrap`/`expect` in production Rust (`clippy::unwrap_used`, `clippy::expect_used`); tests may use them (`allow-unwrap-in-tests`, `allow-expect-in-tests`).
- `eprintln!` + `std::process::exit` in `app/src-tauri/src/lib.rs` stay: `print_stderr` / `exit` restriction lints are NOT enabled.
- TypeScript is pinned to `~6.0.3`: typescript-eslint 8.73 declares `typescript >=4.8.4 <6.1.0`; TS 7.0.2 has no classic compiler API.
- ESLint rules are not type-aware (no `parserOptions.project`), to keep lint fast and independent of the TS version.
- Prettier: `semi: false`, `singleQuote: true`, `tabWidth: 2`, `trailingComma: "all"`, `printWidth: 100` (existing root `.prettierrc.json`).
- Test files (`*.test.{ts,tsx,mjs}`, Rust `#[cfg(test)]` tails and `tests/` dirs) are exempt from size thresholds, not from the comment ban.
- English only; locale data under `app/ui/src/locales/` is the only non-English text and is excluded from cspell.
- Tauri before-commands keep `pnpm --filter @mailstore/ui ...`.
- Scratch files only in `.tmp/` (already gitignored). Run tests by file path; bare `pnpm test` is blocked in subagents.
- Conventional Commits, no co-author or attribution trailers.

## Review Focus

1. `//` inside string literals (`"$schema": "https://…"`, `r#"//"#`, template literals) must not count as a comment — tests in Task 1 (ESLint) and Task 4 (Rust lexer).
2. Doc comments `///`, `//!`, `/** */` and `eslint-disable` directives must be flagged — tests in Task 1 and Task 4.
3. Rust lifetimes (`'a`) and char literals (`'/'`, `'"'`) must not desynchronise the lexer — test in Task 4.
4. Allowlist entries use forward slashes and must match files walked on Windows (`\`) — test in Task 4.
5. CRLF sources (a checkout without `.gitattributes` normalisation) must count the same code lines as LF — test in Task 4.

---

### Task 1: ESLint clean-code config for `app/ui`

**Files:**
- Modify: `app/ui/package.json` (deps, scripts), `app/ui/tsconfig.json`, `app/ui/vite.config.ts`
- Create: `app/ui/tsconfig.node.json`, `app/ui/eslint.config.mjs`, `app/ui/eslint.clean-code.json`, `app/ui/lint/clean-code-config.mjs`, `app/ui/lint/no-comments-rule.mjs`
- Delete: `app/ui/src/vite-env.d.ts` (redundant with tsconfig `types: ["vite/client"]`)
- Test: `app/ui/lint/clean-code-config.test.mjs`

**Interfaces:**
- Produces: `buildCleanCodeConfig(settings: CleanCodeSettings): FlatConfig[]` exported from `app/ui/lint/clean-code-config.mjs`; `CleanCodeSettings` = the JSON shape below. `noCommentsRule` default export of `no-comments-rule.mjs`, rule id `clean-code/no-comments`, messageId `commentFound`.
- Produces: `app/ui/eslint.clean-code.json` exactly:
  `{ "maxLines": 180, "maxLinesPerFunction": 40, "complexity": 10, "maxDepth": 3, "maxParams": 4, "debt": [], "commentAllowlist": [] }` — Task 4's guard reads these five numeric keys.
- Produces: vitest project `checks` (environment `node`, include `lint/**/*.test.mjs`) that Task 2 adds tests to.

- [ ] **Step 1: Pin toolchain and split tsconfig**

devDependencies: `typescript` `~6.0.3` (replacing `^7.0.2`), add `eslint` `^10.15.0`, `@eslint/js` `^10.0.1`, `typescript-eslint` `^8.73.0`, `globals` (latest), `@types/node` `^24`. `tsconfig.json`: `types: ["vite/client"]`, `include: ["src", "vitest.setup.ts"]` (jest-dom augmentation comes from the `@testing-library/jest-dom/vitest` import in `vitest.setup.ts`). `tsconfig.node.json`: same strict options, `types: ["node"]`, `include: ["vite.config.ts"]`. Scripts: `"typecheck": "tsc --noEmit -p tsconfig.json && tsc --noEmit -p tsconfig.node.json"`, `"build": "pnpm run typecheck && vite build"`, `"lint": "eslint --max-warnings 0 ."`. Run `pnpm install` at repo root, then `pnpm --filter @mailstore/ui typecheck` → exit 0.

- [ ] **Step 2: Split vitest into projects**

`vite.config.ts` `test.projects`: `{ extends: true, test: { name: 'ui', environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'], setupFiles: ['./vitest.setup.ts'] } }` and `{ extends: true, test: { name: 'checks', environment: 'node', include: ['lint/**/*.test.mjs'] } }`.

- [ ] **Step 3: Write the failing tests** in `app/ui/lint/clean-code-config.test.mjs`

Each test calls `new ESLint({ cwd: <app/ui dir>, overrideConfigFile: true, overrideConfig: buildCleanCodeConfig(settings) })` and `lintText(code, { filePath: 'src/Fixture.tsx' })` (or the stated path), asserting on the `ruleId`s reported. Generate long fixtures with `Array.from`. Tests:
- `reports a file with 181 code lines` → `max-lines`; 180 code lines plus blank lines → no `max-lines`.
- `reports a function with 41 lines` → `max-lines-per-function`; 40 → none.
- `reports complexity 11` (function with 10 `if`s) → `complexity`; 9 `if`s → none.
- `reports nesting depth 4` → `max-depth`; depth 3 → none.
- `reports 5 parameters` → `max-params`; 4 → none.
- `reports line, block, JSDoc and eslint-disable comments` → four `clean-code/no-comments` messages for `// a`, `/* b */`, `/** c */`, `// eslint-disable-next-line`.
- `ignores // inside strings and template literals` → `const url = 'https://x.dev'` and `` `a//b` `` produce no `clean-code/no-comments`.
- `reports literal text in JSX` → `<p>Hello</p>`, `<p>{'Hello'}</p>`, `<img alt="Logo" />` each → `no-restricted-syntax`; `<p>{t('greeting')}</p>` and `<p> </p>` → none.
- `exempts test files from thresholds but not from the comment ban` → `src/Fixture.test.tsx` with 181 lines + `// x` reports only `clean-code/no-comments`.
- `exempts debt files from thresholds` → settings with `debt: ['src/Legacy.tsx']`, 181 lines at that path → no `max-lines`.
- `exempts allowlisted files from the comment ban` → `commentAllowlist: ['src/Crypto.tsx']` → no `clean-code/no-comments`.

- [ ] **Step 4: Run to verify failure**

Run: `pnpm --filter @mailstore/ui exec vitest run lint/clean-code-config.test.mjs`
Expected: FAIL, cannot resolve `./clean-code-config.mjs`.

- [ ] **Step 5: Implement**

`no-comments-rule.mjs`: `Program` visitor reports every `sourceCode.getAllComments()` entry whose `type` is not `Shebang`. `clean-code-config.mjs` returns, in order: global `ignores: ['dist/**', 'node_modules/**']`; `js.configs.recommended`; `...tseslint.configs.recommended`; `globals.browser` for `src/**`, `globals.node` for `*.{ts,mjs}` and `lint/**`; a block for `**/*.{ts,tsx,mjs}` with the `clean-code` plugin and rules `max-lines` (`skipBlankLines`, `skipComments`), `max-lines-per-function` (same skips), `complexity`, `max-depth`, `max-params`, `clean-code/no-comments` — all `error`; a `**/*.tsx` block with `no-restricted-syntax` selectors `JSXText[value=/[A-Za-z]/]`, `JSXExpressionContainer > Literal[value=/[A-Za-z]/]`, `JSXAttribute[name.name=/^(alt|title|placeholder|aria-label)$/] > Literal`, message `User-facing text must go through an i18n key.`; a `**/*.test.{ts,tsx,mjs}` block turning off the five thresholds and `no-restricted-syntax`; a `settings.debt` block turning off the five thresholds; a `settings.commentAllowlist` block turning off `clean-code/no-comments` (omit the last two blocks when their list is empty). `eslint.config.mjs`: import the JSON with `with { type: 'json' }` and `export default buildCleanCodeConfig(settings)`.

- [ ] **Step 6: Verify**

Run: `pnpm --filter @mailstore/ui exec vitest run lint/clean-code-config.test.mjs` → PASS. Run: `pnpm --filter @mailstore/ui lint` → exit 0 on the real tree (fix real findings in code, never by disabling).

- [ ] **Step 7: Commit**

`git commit -m "feat(ui): enforce clean-code thresholds, comment ban and i18n strings with ESLint"`

---

### Task 2: Prettier and cspell checks

**Files:**
- Modify: `app/ui/package.json`, root `package.json`
- Create: `app/ui/.prettierignore`, `cspell.json`, `cspell-words.txt`
- Test: `app/ui/lint/prettier.test.mjs`, `app/ui/lint/cspell.test.mjs`

**Interfaces:**
- Consumes: vitest project `checks` (Task 1).
- Produces: scripts `format:check` and `spell` in `app/ui`; root scripts `lint`, `typecheck`, `format:check`, `spell`, each `pnpm --filter @mailstore/ui <script>`.

- [ ] **Step 1: Write the failing tests**

`prettier.test.mjs`: `rejects code that breaks the repository style` → `prettier.check('const a = "x";\n', { ...(await prettier.resolveConfig(<app/ui/src/Fixture.ts>)), filepath: 'Fixture.ts' })` is `false`; `accepts code in the repository style` → `"const a = 'x'\n"` is `true`.
`cspell.test.mjs`, via `cspell-lib` `spellCheckDocument` with the root `cspell.json`: `flags a misspelled word in code` → a declaration whose identifier starts with a transposed-letter misspelling of "receive" yields an issue with exactly that misspelled word; `accepts words from cspell-words.txt` → `const tauriVault = 1` yields no issues; `ignores locale files` → document uri `app/ui/src/locales/it.json` with an Italian word is reported as excluded (`checked: false`).

- [ ] **Step 2: Run to verify failure**

Run: `pnpm --filter @mailstore/ui exec vitest run lint/prettier.test.mjs lint/cspell.test.mjs` → FAIL (modules not installed / config missing).

- [ ] **Step 3: Implement**

devDependencies in `app/ui`: `prettier` `^3.10.1`, `cspell` `^10.5.2`, `cspell-lib` (same major). `app/ui/.prettierignore`: `dist`, `node_modules`. Scripts: `"format:check": "prettier --check ."`, `"spell": "cspell --no-progress --gitignore --root ../.. --config ../../cspell.json \"**\""`. Root `cspell.json`: `version: "0.2"`, `language: "en"`, `dictionaryDefinitions` + `dictionaries` loading `cspell-words.txt` (`addWords: true`), `ignorePaths`: `Cargo.lock`, `pnpm-lock.yaml`, `**/icons/**`, `**/gen/**`, `**/target/**`, `**/node_modules/**`, `**/dist/**`, `app/ui/src/locales/**`, `.worktrees/**`, `.tmp/**`, `.superpowers/**`, `.git/**`. Seed `cspell-words.txt` (one per line, sorted): `schengatto`, `mailstore`, `tauri`, `rolldown`, `jsdom`, `vitest`, `icns`, `nsis`; add further entries only for real proper nouns and technical terms the run reports, fix real typos instead.

- [ ] **Step 4: Verify**

Run the two test files → PASS. Run `pnpm format:check` and `pnpm spell` from the root → exit 0 (run `prettier --write` on `app/ui` if the existing files need it).

- [ ] **Step 5: Commit**

`git commit -m "feat: add Prettier and cspell checks with fixtures"`

---

### Task 3: Clippy thresholds, workspace lints, xtask crate and clippy fixture

**Files:**
- Create: `clippy.toml`, `.cargo/config.toml`, `xtask/Cargo.toml`, `xtask/src/main.rs`, `xtask/src/lib.rs`, `xtask/src/workspace_lints.rs`, `xtask/src/guard_error.rs`, `xtask/fixtures/clippy-violations/Cargo.toml`, `xtask/fixtures/clippy-violations/src/lib.rs`
- Modify: root `Cargo.toml` (members + `[workspace.lints.clippy]`), the 7 member manifests (`crates/*/Cargo.toml`, `app/src-tauri/Cargo.toml`) plus `xtask/Cargo.toml` (`[lints] workspace = true`), `app/src-tauri/tauri.conf.json` (CSP), `app/src-tauri/.gitignore` (drop dead `/target/`)
- Test: `xtask/tests/clippy_fixture.rs`

**Interfaces:**
- Produces: `pub enum GuardError` (`thiserror`; variants `Io { path: PathBuf, source: std::io::Error }`, `Toml { path: PathBuf, source: toml::de::Error }`, `Json { path: PathBuf, source: serde_json::Error }`, `MissingKey { path: PathBuf, key: String }`) in `xtask/src/guard_error.rs`.
- Produces: `pub fn workspace_lint_flags(root_manifest: &str) -> Result<Vec<String>, GuardError>` in `workspace_lints.rs`: `[workspace.lints.clippy]` / `[workspace.lints.rust]` entries (string level or `{ level, priority }`) to `-A|-W|-D|-F [clippy::]name`.
- Produces: `pub fn declares_workspace_lints(member_manifest: &str) -> bool` (true iff `[lints] workspace = true`), used by Task 4.
- Produces: package `xtask` (lib + bin), cargo aliases in `.cargo/config.toml`: `lint = "clippy --workspace --all-targets -- -D warnings"`, `guard = "run --quiet -p xtask -- guard"` (the `guard` subcommand lands in Task 4; until then `main` exits 2 with a usage line).

- [ ] **Step 1: Write the clippy config**

`clippy.toml`: `too-many-lines-threshold = 40`, `cognitive-complexity-threshold = 10`, `excessive-nesting-threshold = 5`, `too-many-arguments-threshold = 4`, `allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`. Nesting is 5 because clippy counts the function body and the enclosing `impl`/`mod` as levels (measured: with 5, three nested blocks inside a method pass and four fail). Root `[workspace.lints.clippy]`: `too_many_lines`, `cognitive_complexity`, `excessive_nesting`, `too_many_arguments`, `unwrap_used`, `expect_used`, all `"warn"` (CI turns warnings into errors with `-D warnings`). Add `xtask` to `members`; add `[lints] workspace = true` to every member.

- [ ] **Step 2: Write the fixture crate and the failing test**

Fixture `xtask/fixtures/clippy-violations`: own empty `[workspace]` table, edition 2024, no deps; `src/lib.rs` holds one function per lint, each just past the repo threshold and below clippy's default: 41–60 lines, 5 parameters, cognitive complexity 11–20, a method with four nested blocks inside an `impl`, one `.unwrap()`, one `.expect("x")`.
`xtask/tests/clippy_fixture.rs` test `fixture_trips_every_configured_clippy_lint`: read root `Cargo.toml`, get flags with `workspace_lint_flags`, run `env!("CARGO") clippy --manifest-path xtask/fixtures/clippy-violations/Cargo.toml --target-dir target/clippy-fixture --message-format=json --quiet -- <flags>`, collect every `message.code.code`, assert it contains each of `clippy::too_many_lines`, `clippy::cognitive_complexity`, `clippy::excessive_nesting`, `clippy::too_many_arguments`, `clippy::unwrap_used`, `clippy::expect_used`. Unit tests in `workspace_lints.rs`: string level → `-W clippy::unwrap_used`; table level `deny` → `-D …`; `[lints] workspace = true` → true, missing table → false.

- [ ] **Step 3: Run to verify failure**

Run: `cargo test -p xtask` → FAIL (functions missing).

- [ ] **Step 4: Implement** `workspace_lints.rs`, `guard_error.rs`, `lib.rs` (module declarations), `main.rs` (usage stub). xtask deps: `toml`, `serde_json`, `thiserror`, `ra-ap-rustc_lexer` (used in Task 4).

- [ ] **Step 5: Tighten Tauri security and clean up**

`tauri.conf.json` `app.security`: `"csp": "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost"`, `"devCsp": "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:5173"`. Remove `/target/` from `app/src-tauri/.gitignore`.

- [ ] **Step 6: Verify**

Run: `cargo test -p xtask` → PASS. Run: `cargo lint` → exit 0 on the real workspace (fix findings in code; `#[expect(clippy::…, reason = "…")]` only with a board task). Run: `cargo build -p mailstore-app` → exit 0 (CSP parses). Run: `pnpm spell` → exit 0.

- [ ] **Step 7: Commit**

`git commit -m "feat: enforce clean-code thresholds with clippy and workspace lints"`

---

### Task 4: Rust source guard (`cargo guard`) and docs

**Files:**
- Create: `xtask/src/thresholds.rs`, `xtask/src/rust_source.rs`, `xtask/src/config_mirror.rs`, `xtask/src/guard.rs`, `source-guard.json`
- Modify: `xtask/src/lib.rs`, `xtask/src/main.rs`, `docs/architecture/clean-code.md` (Enforcement section), `CLAUDE.md` (Checks section)
- Test: unit tests inside each new module

**Interfaces:**
- Consumes: `GuardError`, `declares_workspace_lints` (Task 3); `app/ui/eslint.clean-code.json` keys (Task 1).
- Produces:
  - `pub struct Thresholds { pub file_lines: usize, pub function_lines: usize, pub complexity: usize, pub nesting: usize, pub parameters: usize }`, `pub const CLEAN_CODE: Thresholds` = 180/40/10/3/4, `pub const CLIPPY_NESTING_OFFSET: usize = 2`.
  - `pub struct Violation { pub path: PathBuf, pub line: Option<usize>, pub message: String }` with `Display` `path:line: message`.
  - `pub fn comment_lines(source: &str) -> Vec<usize>` (1-based lines that start a comment token, doc comments included).
  - `pub fn code_line_count(source: &str) -> usize` (lines holding at least one non-whitespace, non-comment token, stopping at the first line that is exactly `#[cfg(test)]` after trimming).
  - `pub fn check_clippy_config(text: &str, thresholds: &Thresholds) -> Vec<String>` and `pub fn check_eslint_config(text: &str, thresholds: &Thresholds) -> Result<Vec<String>, GuardError>` (mismatch messages name the key, expected and found values; clippy nesting expected `nesting + CLIPPY_NESTING_OFFSET`).
  - `pub fn run_guard(repo_root: &Path) -> Result<Vec<Violation>, GuardError>`.
  - `source-guard.json`: `{ "commentAllowlist": [], "fileLengthDebt": [] }` (repo-relative, forward slashes).

- [ ] **Step 1: Write the failing tests**

`rust_source.rs`: `flags_line_block_and_doc_comments` (`// a`, `/* b */`, `/// c`, `//! d` → lines 1–4); `ignores_comment_markers_inside_strings` (`"https://x"`, `r#"// x"#`, `b"//"` → empty); `survives_lifetimes_and_char_literals` (`fn f<'a>(s: &'a str) -> char { '/' }` then `let q = '"'; // z` → only the `// z` line); `counts_only_code_lines` (blank and comment-only lines excluded); `stops_counting_at_cfg_test`; `counts_crlf_like_lf` (same source with `\r\n` → same count).
`config_mirror.rs`: `accepts_matching_clippy_config`; `reports_relaxed_clippy_threshold` (`too-many-lines-threshold = 41` → message containing `too-many-lines-threshold`, `40`, `41`); `reports_missing_clippy_key`; `accepts_matching_eslint_config`; `reports_relaxed_eslint_threshold` (`maxDepth: 4`).
`guard.rs` (temp dir under `std::env::temp_dir()` built per test): `reports_comment_outside_allowlist`; `accepts_comment_in_allowlisted_file` (allowlist `crates/a/src/lib.rs` matches the walked Windows path); `reports_file_over_180_code_lines` and `accepts_file_in_file_length_debt`; `reports_member_without_workspace_lints`; `skips_target_node_modules_and_fixtures` (violations under `target/`, `node_modules/`, `xtask/fixtures/` are not reported).

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p xtask` → FAIL.

- [ ] **Step 3: Implement**

`rust_source.rs` uses `ra_ap_rustc_lexer::tokenize` (tokens `LineComment` / `BlockComment` are comments; track line numbers by counting `\n` in each token's text). `guard.rs` walks `crates/`, `app/src-tauri/`, `xtask/` for `.rs` files, skipping directories named `target`, `node_modules`, `gen` and the path `xtask/fixtures`; reads members from root `Cargo.toml` `workspace.members` (expand a trailing `/*` by listing directories); checks each member manifest, `clippy.toml`, `app/ui/eslint.clean-code.json`; normalises paths to forward slashes before matching `source-guard.json`. `main.rs` `guard` subcommand: `run_guard(current dir)`, print each violation to stderr, exit 1 if any, 0 otherwise; `GuardError` → exit 2.

- [ ] **Step 4: Verify**

Run: `cargo test -p xtask` → PASS. Run: `cargo guard` at repo root → exit 0 on the real tree. Run: `cargo lint` → exit 0 (the guard itself obeys the thresholds).

- [ ] **Step 5: Document the checks**

`docs/architecture/clean-code.md`: add an `## Enforcement` section listing each command and what it enforces (`cargo fmt --check`, `cargo lint`, `cargo guard`, `cargo test --workspace`, `pnpm lint`, `pnpm typecheck`, `pnpm format:check`, `pnpm spell`, `pnpm --filter @mailstore/ui exec vitest run`), the clippy nesting offset (+2: function body and enclosing `impl`), and `source-guard.json` as the Rust allowlist/debt file. `CLAUDE.md`: a short `## Checks` section with the same command list. Run `pnpm spell` → exit 0.

- [ ] **Step 6: Commit**

`git commit -m "feat: add Rust source guard for comments, file length and threshold mirroring"`

---

### Final gate (gate-runner, after Task 4)

From the worktree root, all exit 0: `cargo fmt --check`, `cargo lint`, `cargo guard`, `cargo test --workspace`, `pnpm lint`, `pnpm typecheck`, `pnpm format:check`, `pnpm spell`, `pnpm --filter @mailstore/ui exec vitest run`, `pnpm --filter @mailstore/ui build`. Then merge `feat/mail-16-clean-code-enforcement` into `main` and push over HTTPS.
