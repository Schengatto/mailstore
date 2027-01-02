# Clean code

The coding standard of this repository. It derives from the Codepress Workspace standard
and Robert C. Martin's *Clean Code*, and applies to all production code: Rust crates under
`crates/` and `app/src-tauri/`, TypeScript under `app/ui/`. Test code follows the naming and
language rules but not the size thresholds.

Every rule below is enforced in CI. A rule that is not enforced is a wish, not a standard.

## Thresholds

| Measure | Threshold | Rust (clippy, `-D warnings`) | TypeScript (ESLint, `--max-warnings 0`) |
|---|---|---|---|
| Lines per file (no blanks, no comments) | 180 | source guard | `max-lines` |
| Lines per function | 40 | `too_many_lines` | `max-lines-per-function` |
| Cyclomatic / cognitive complexity | 10 | `cognitive_complexity` | `complexity` |
| Nesting depth inside a function | 3 | `excessive_nesting` | `max-depth` |
| Parameters per function | 4 | `too_many_arguments` | `max-params` |

Rust thresholds live in `clippy.toml`, TypeScript thresholds in `eslint.clean-code.json`.
The source guard repeats them, so relaxing one is a visible change in two places, with the
reason in the commit message. Known exceptions go in the `debt` list of
`eslint.clean-code.json` (paths relative to `app/ui`), in `fileLengthDebt` of
`source-guard.json` (Rust file length only, repo-relative paths), or as a
`#[expect(clippy::..., reason = "...")]` on the item; all are tracked as board tasks to pay
back.

## Language

- English only: identifiers, file and folder names, database tables and columns, error
  codes, log messages, commit messages, docs.
- The only non-English text in the repository is translation data in `app/ui/src/locales/`.
- User-facing strings never appear as literals in components; they go through i18n keys.
- CI runs `cspell` (English dictionary plus `cspell-words.txt`) over code and docs.

## Comments

- Code explains itself: no comments. A comment that explains *what* means the code needs a
  better name or a smaller function.
- Two exceptions only:
  1. a function whose complexity is inherent (cryptographic framing, protocol parsing):
     one short block stating the invariant it upholds;
  2. the public API of something meant to be reused outside this repository (none today).
- No commented-out code, no TODOs, no dates, ticket ids or decision history in code:
  those belong in commits, the board and Archivist.
- The Rust source guard (`cargo guard`) fails on any comment token in Rust files, tests
  included, outside an explicit allowlist; ESLint enforces the same ban on TypeScript.

## Names

- Intention-revealing and searchable: `elapsed_days`, not `d`; `is_vault_locked`, not `check`.
- Types are nouns (`KeySlot`, `BlobStore`); functions are verbs (`unlock_vault`, `fetch_folder`).
- No `Manager`, `Data`, `Info`, `Helper`, `Util` suffixes; no near-duplicates (`MessageData`
  vs `MessageInfo`).
- A name does not lie about its type: `accounts_by_id` for a map, not `account_list`.

## Functions

- Do one thing at one level of abstraction; read top-down (stepdown rule).
- Zero to two parameters is normal; more than two means a parameter struct.
- No hidden side effects; a function named `get_*` does not write.
- Prefer early returns over nested conditions; prefer iterator chains over manual loops
  with flags.
- No redundant loops: one pass over a collection when one pass is enough.

## Errors

- Rust: `Result<T, E>` with a typed error enum per crate (`thiserror`); no `unwrap`/`expect`
  in production code (clippy `unwrap_used`, `expect_used`); `anyhow` only in binaries.
- No `Option` used to signal failure; no sentinel values.
- Errors crossing the IPC boundary are stable codes (`VaultLocked`, `ImapAuthFailed`) that
  the UI maps to translated messages.
- TypeScript: no `null` returns for failure; throw typed errors or return discriminated unions.

## Structure

- Single responsibility per module and type; dependencies point inward:
  `app/src-tauri` → `mailstore-core` → feature crates → `mailstore-vault`.
- Feature crates never depend on Tauri or on each other sideways unless listed in the spec.
- Platform-specific code exists only behind the `PlatformServices` trait.
- Law of Demeter: no `a.b().c().d()` chains reaching into another module's internals.

## Tests

- New or changed code ships with unit tests in the same change.
- F.I.R.S.T.: fast, independent, repeatable, self-validating, timely.
- Test names describe behaviour: `unlock_with_wrong_password_returns_invalid_credentials`.
- Security invariants (read-only IMAP, no plaintext on media in encrypted mode, lock
  enforcement) each have a dedicated test that fails if the invariant breaks.

## Formatting

- Rust: `rustfmt` defaults, `cargo fmt --check` in CI.
- TypeScript: Prettier with `semi: false`, `singleQuote: true`, `tabWidth: 2`,
  `trailingComma: "all"`, `printWidth: 100`.
- Related lines stay together; declarations sit next to their first use.

## Enforcement

Every command runs from the repository root and must exit 0 before work is integrated.

| Command | Enforces |
|---|---|
| `cargo fmt --check` | Rust formatting |
| `cargo lint` | clippy with `-D warnings`: function length, complexity, nesting, parameters, no `unwrap`/`expect` in production code |
| `cargo guard` | Rust comment ban, file length, `[lints] workspace = true` in every member, `clippy.toml` and `eslint.clean-code.json` matching the thresholds |
| `cargo test --workspace` | unit tests, including the clippy fixture that proves each lint fires |
| `pnpm lint` | ESLint: thresholds, comment ban, i18n strings |
| `pnpm typecheck` | TypeScript |
| `pnpm format:check` | Prettier |
| `pnpm spell` | cspell over code and docs |
| `pnpm --filter @mailstore/ui exec vitest run` | UI tests |

- Clippy flags a block when its depth exceeds `excessive-nesting-threshold`, and the
  enclosing `impl` or `mod` counts as a level. `clippy.toml` sets the threshold to 5: methods
  inside an `impl` get 3 nested blocks, free functions get 4, and a method inside an inline
  `mod` plus `impl` gets only 2. This is a known clippy limit; the TypeScript limit stays 3.
  The fixture under `xtask/fixtures` pins both boundaries.
- `source-guard.json` is the Rust allowlist and debt file: `commentAllowlist` lists files
  that may hold comments, `fileLengthDebt` lists files allowed to exceed the file length.
  Paths are repo-relative with forward slashes. Both lists are empty today. The guard fails
  on a stale entry: a path that matches no scanned file, an allowlisted file without
  comments, or a debt file within the length limit.
- `cargo guard` locates the repository root by walking up from the current directory to the
  first one holding `source-guard.json`, so it works from any subdirectory. Exit codes: 0
  clean, 1 violations, 2 usage or configuration error.
- The comment ban applies to tests too. Files under `tests/` and `#[cfg(test)]` tails are
  exempt from file length only.
