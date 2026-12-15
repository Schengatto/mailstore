# Security policy

MailStore exists to keep a private copy of your email safe. Security reports are the most
valuable contribution this project can receive, and they are handled before any other work.

## Supported versions

MailStore is pre-1.0. Only the latest release and the `main` branch receive security fixes.

| Version        | Supported |
| -------------- | --------- |
| latest release | yes       |
| `main`         | yes       |
| older releases | no        |

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a vulnerability.**

Report it privately through GitHub:

1. Open the [Security tab](https://github.com/Schengatto/mailstore/security) of the repository.
2. Choose **Report a vulnerability**.
3. Describe the issue, the affected version or commit, and the steps to reproduce it.
   A proof of concept is welcome but not required.

If you cannot use GitHub, write to the email address on the
[maintainer's GitHub profile](https://github.com/Schengatto) with `[mailstore security]` in
the subject.

## What to expect

- Acknowledgement within 7 days.
- A first assessment (confirmed, needs more information, or not a vulnerability) within
  14 days.
- A fix, a GitHub security advisory and a CVE when appropriate. You are credited in the
  advisory unless you prefer to stay anonymous.
- Coordinated disclosure: please give us up to 90 days to ship a fix before you publish
  details.

## Scope

In scope, among others:

- Any way to read archive content (messages, attachments, catalog, metadata) without the
  passphrase or the recovery code.
- Plaintext reaching the archive media while encryption is enabled.
- Any way to make MailStore write to, flag, move or delete anything on the IMAP server.
- Leaks of IMAP passwords, OAuth tokens or vault keys (logs, crash reports, temp files,
  key material left in memory where the design requires wiping it).
- Data commands that succeed while the vault is locked.
- Weaknesses in the cryptographic constructions described in
  [docs/architecture/vault-format.md](docs/architecture/vault-format.md) and
  [docs/architecture/blob-format.md](docs/architecture/blob-format.md).
- Malicious messages (crafted MIME, headers, attachments) that compromise the app.

Out of scope:

- Attacks that need an already compromised operating system or user account on the machine
  where the vault is unlocked (key logging malware, memory dumps of a running, unlocked session).
- Weak passphrases chosen by the user.
- Vulnerabilities in third-party dependencies without a demonstrated impact on MailStore;
  report those upstream.

## Security design

The threat model and the cryptographic design are summarized in the
[README](README.md#security-model) and specified in
[docs/architecture/](docs/architecture/). Reviews of the design itself are welcome as
ordinary issues, as long as they do not disclose an exploitable flaw.
