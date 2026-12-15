# Contributing to MailStore

Thank you for your interest in MailStore. This project protects people's private mail, so we
value careful, well-tested changes over fast ones, and every contribution is welcome: code,
tests, reviews of the security design, provider entries, documentation, bug reports.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ways to contribute

- **Report a bug** with the [bug report form](https://github.com/Schengatto/mailstore/issues/new/choose).
  Never paste passwords, tokens, recovery codes or real email content.
- **Report a vulnerability** privately, as described in [SECURITY.md](SECURITY.md). Never in a
  public issue.
- **Propose a feature** with the feature request form. For larger changes, open an issue
  first and agree on the approach before writing code: it saves both of us time.
- **Review the design.** The formats and protocols are specified in
  [docs/architecture/](docs/architecture/). Questions and critiques of the cryptography are
  especially valuable.
- **Add or fix a mail provider** in [providers/catalog.toml](providers/catalog.toml), following
  the [provider catalog guide](docs/architecture/provider-catalog.md).
- **Pick an issue** labelled `good first issue` or `help wanted`. Comment on it so nobody else
  works on the same thing.

## Ground rules

These invariants are not negotiable; a pull request that breaks one is not merged.

1. **The IMAP layer never mutates server state.** Only `EXAMINE` and `BODY.PEEK[]` fetches;
   never `SELECT`, `STORE`, `COPY`, `MOVE`, `EXPUNGE`, `APPEND` or `DELETE`. A source guard test
   enforces it.
2. **In encrypted mode no plaintext reaches the archive media**, temporary files included.
3. **While the vault is locked, every data command fails** with `VaultLocked`.
4. **No custom cryptography.** Use the existing primitives in `mailstore-vault`; changing a
   construction or a format needs an issue and an update of the matching document in
   `docs/architecture/` first.
5. **Business logic is shared by every platform.** Only `PlatformServices` implementations
   differ between targets.
6. **No secrets in the repository**: no OAuth client ids, tokens, passwords or real mail in
   code, tests or fixtures. A guard test rejects real-looking Google credentials.

## Development setup

Install the prerequisites listed in the README under
[Build from source](README.md#build-from-source), then:

```sh
git clone https://github.com/<your-user>/mailstore.git
cd mailstore
pnpm install
pnpm tauri dev
```

Useful commands:

| Command                                | Purpose                                         |
| -------------------------------------- | ----------------------------------------------- |
| `cargo test --workspace`               | Rust tests                                      |
| `cargo test -p mailstore-vault`        | Tests of one crate                              |
| `cargo bindings`                       | Regenerate `app/ui/src/bindings.ts` after an IPC change |
| `pnpm --filter @mailstore/ui exec vitest run` | UI tests                                 |

Tests never need a real mail account: `mailstore-imap-fake` and `mailstore-oauth-fake` provide
local fake servers.

## Coding standard

The binding standard is [docs/architecture/clean-code.md](docs/architecture/clean-code.md),
and CI enforces it. In short:

- English only, for identifiers, messages, docs and commit messages.
- No code comments, except a short invariant note on an inherently complex function. Names
  should make the code self-explanatory.
- Small units: at most 180 lines per file, 40 lines per function, complexity 10, nesting 3,
  4 parameters.
- New or changed code comes with unit tests.
- Formatting by `rustfmt` and Prettier; spelling checked by cspell. Add legitimate new words
  to [cspell-words.txt](cspell-words.txt).

## Checks

Run all of them from the repository root before opening a pull request; CI runs the same
list on Windows and Linux.

```sh
cargo fmt --check
cargo lint
cargo guard
cargo test --workspace
pnpm lint
pnpm typecheck
pnpm format:check
pnpm spell
pnpm --filter @mailstore/ui exec vitest run
```

`cargo lint` and `cargo guard` are aliases defined in [.cargo/config.toml](.cargo/config.toml):
clippy with warnings as errors, and the source guard that enforces file size and the comment
ban.

## Commits and pull requests

- Work on a branch of your fork, one topic per pull request.
- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages and for
  the pull request title, for example `feat(store): keyset message listing` or
  `fix(imap): reject a server without STARTTLS`. Releases and the changelog are generated from
  them by release-please, so the type matters: `feat` and `fix` appear in the changelog,
  `docs`, `test`, `refactor` and `chore` do not.
- Fill in the pull request template, link the issue, and explain how you tested the change.
- Keep the diff focused. Unrelated refactors go in their own pull request.
- Update the matching document in `docs/architecture/` when you change a format, a protocol
  rule or an IPC contract.

### CI on pull requests from forks

For security reasons, a maintainer has to approve CI runs for pull requests coming from forks,
and those runs use GitHub-hosted runners. A pull request that changes files under
`.github/` gets a closer review before CI is approved. Please be patient if CI does not start
immediately.

## Licensing of contributions

MailStore is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Unless you
state otherwise, any contribution you submit for inclusion in this project, as defined in the
Apache-2.0 license, is dual-licensed as above, without any additional terms or conditions.
