## What and why

<!-- What this pull request changes and the problem it solves. Link the issue: Closes #123 -->

## How it was tested

<!-- Tests added or changed, manual checks, platforms tried. -->

## Checklist

- [ ] The title follows [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:` ...).
- [ ] New or changed code has unit tests.
- [ ] All checks in [CONTRIBUTING.md](../CONTRIBUTING.md#checks) pass locally.
- [ ] The IMAP layer still never mutates server state (only `EXAMINE` and `BODY.PEEK[]`).
- [ ] No plaintext reaches the archive media in encrypted mode.
- [ ] No secrets, tokens or personal data in code, tests, fixtures or logs.
- [ ] Docs in `docs/architecture/` updated when a format or a contract changed.
