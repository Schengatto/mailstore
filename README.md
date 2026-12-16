# MailStore

**Your email, archived on a disk you own: encrypted, portable, and never touched on the server.**

[![CI](https://github.com/Schengatto/mailstore/actions/workflows/ci.yml/badge.svg)](https://github.com/Schengatto/mailstore/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

MailStore is a desktop app that mirrors your IMAP mailboxes into a single archive folder on a
USB stick or an external disk. The archive is deduplicated, full-text searchable, encrypted end
to end, and opens on any of your computers. MailStore only reads from your mail server: it never
deletes, moves or flags a single message there.

> [!WARNING]
> **Pre-alpha.** The storage, encryption, sync and search engine are built and tested, but the
> user interface is still being written: today the app opens an empty window. MailStore is not
> ready to protect real mail yet. Star or watch the repository to follow progress, and see
> [Project status](#project-status) for what works.

## Why MailStore

Your mail is probably the most complete record of your life: contracts, invoices, medical
reports, private conversations, password resets. Yet most people keep it in one place only, on
a provider's server, where it can disappear with a closed account, a full quota, a compromised
password or a policy change. Desktop mail clients help, but they usually keep a plaintext copy
inside a profile folder that is tied to one machine.

MailStore takes a different path:

- **A copy you own.** The archive lives on your own media, works offline and needs no cloud,
  no account and no server of ours. There is no server of ours.
- **Encrypted at rest, for real.** Without your passphrase or your recovery code, a lost or
  stolen disk reveals neither your messages nor your attachments, nor which messages they
  are.
- **Harmless to your mailbox.** The IMAP layer opens folders read-only. A bug in MailStore
  cannot delete your mail, because MailStore never sends a command that could.
- **Portable.** One folder, same format on Windows and Linux. Plug the disk into another
  computer and open it there.
- **Open and verifiable.** Every format and every protocol rule is documented in
  [docs/architecture/](docs/architecture/), so you do not have to trust us: you can check.

## Security model

Security is the first design goal. Every other feature is weighed against it.

### Principles

1. **No custom cryptography.** Only standard, well-reviewed constructions from the
   [RustCrypto](https://github.com/RustCrypto) project and SQLCipher.
2. **No plaintext on the archive media.** In encrypted mode nothing readable is written to the
   disk that holds the archive, not even temporary files.
3. **Read-only toward the mail server**, enforced by code and by a test that scans the source.
4. **Locked by default.** While the vault is locked, every data command fails; keys live only
   in memory and are wiped on lock, on idle timeout and on exit.
5. **Your credentials stay in the archive.** IMAP passwords and OAuth tokens are stored inside
   the encrypted catalog, never in plain configuration files.

### How the archive is protected

| Layer                  | Construction                                                                                                                                                |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Master key             | A random 256-bit data encryption key (DEK). It never changes; changing the passphrase only re-wraps it.                                                     |
| Passphrase             | Argon2id (64 MiB, 3 iterations by default, calibrated to about 1 second on the creating device) derives the key that wraps the DEK with XChaCha20-Poly1305. |
| Recovery code          | A random 128-bit code, shown once at creation, wraps a second copy of the DEK. It opens the archive if you forget the passphrase.                           |
| Subkeys                | HKDF-SHA256 derives separate keys for the catalog, the message blobs and the blob names, bound to the archive id.                                           |
| Catalog (`catalog.db`) | SQLCipher: metadata, the full-text index, credentials and tokens are encrypted as a whole database.                                                         |
| Messages (`blobs/`)    | Each raw message is compressed with zstd, then encrypted with XChaCha20-Poly1305 in STREAM mode, in 64 KiB chunks bound to the archive.                     |
| Blob names             | HMAC-SHA256 of the message hash, so file names do not reveal which messages are stored.                                                                     |
| IMAP connection        | TLS with certificate verification always on; no fallback to an unencrypted connection.                                                                      |

Full specifications: [vault format](docs/architecture/vault-format.md),
[blob format](docs/architecture/blob-format.md),
[vault session](docs/architecture/vault-session.md),
[catalog](docs/architecture/catalog.md), [IMAP session](docs/architecture/imap-session.md),
[OAuth](docs/architecture/oauth.md).

### What it protects against, and what it does not

MailStore protects your archive against anyone who gets hold of the disk while the vault is
locked: a lost USB stick, a stolen laptop bag, a repair shop, a cloud backup of the folder.

What stays visible on the media: the `vault.json` header (archive id, key-derivation
parameters, salts and the wrapped key, but no key), the number and size of the blob files, and
the `.lock` file of the device that has the archive open.

MailStore does **not** protect against:

- malware or another person with access to your computer **while the vault is unlocked**;
- a weak passphrase: choose a long one, and store the recovery code offline;
- an archive created in **unencrypted mode**, where everything, credentials included, is in
  the clear by design.

Found a weakness? Please read [SECURITY.md](SECURITY.md) and report it privately.

## Project status

| Area                                                     | Status                                     |
| -------------------------------------------------------- | ------------------------------------------ |
| Encrypted vault, passphrase, recovery code, auto-lock    | Done (backend)                             |
| Encrypted catalog and deduplicated blob store            | Done (backend)                             |
| Archive portability between Windows and Linux            | Done, tested in CI on every commit         |
| Provider catalog (Gmail, Outlook, iCloud, Fastmail, ...) | Done (backend)                             |
| Read-only IMAP sync engine                               | Done (backend), not yet exposed to the app |
| OAuth sign-in for Google and Microsoft                   | Done (backend), not yet exposed to the app |
| Accounts, folders, message list and full-text search API | Done (backend)                             |
| Desktop user interface                                   | In progress                                |
| MIME parsing, full-text extraction, attachment listing   | Done (backend)                             |
| Message body, HTML and attachment viewer in the app      | Planned                                    |
| Linux packages (AppImage, deb)                           | Planned (milestone M2)                     |
| iOS app                                                  | Planned (milestone M3)                     |
| Importer for archives of the legacy Electron app         | Planned                                    |

Roadmap milestones: **M1** Windows, **M2** Linux, **M3** iOS. macOS is not a target for now.

## Installation

### Windows

Installers are published on the [Releases](https://github.com/Schengatto/mailstore/releases)
page once a release is public.

1. Download `MailStore_<version>_x64-setup.exe`.
2. Run it. The installer is not code-signed yet, so Windows SmartScreen may warn you: choose
   **More info**, then **Run anyway**, only if you downloaded the file from this repository.
3. Start **MailStore** from the Start menu.

Requirements: Windows 10 or 11, 64-bit, with the Microsoft Edge WebView2 runtime (preinstalled
on Windows 11).

### Linux

No packages are published yet. Build from source as described below; the build can produce an
AppImage and a `.deb`.

### Build from source

#### Prerequisites

All platforms:

- [Rust](https://rustup.rs/) through rustup. The exact toolchain (1.99.1) is pinned in
  [rust-toolchain.toml](rust-toolchain.toml) and installs itself on the first build.
- [Node.js](https://nodejs.org/) 24.15 (see [.nvmrc](.nvmrc)).
- [pnpm](https://pnpm.io/) 12.18: run `corepack enable` once, and Node picks the version pinned
  in [package.json](package.json).

Windows:

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
  the **Desktop development with C++** workload.
- The MSVC Rust host. If rustup was installed from Git Bash, switch it:

  ```powershell
  rustup set default-host x86_64-pc-windows-msvc
  ```

- [Strawberry Perl](https://strawberryperl.com/), needed to compile the OpenSSL that SQLCipher
  bundles. The Perl shipped with Git for Windows does not work for this.
- WebView2 runtime (preinstalled on Windows 11).

Linux (Debian, Ubuntu and derivatives):

```sh
sudo apt-get update
sudo apt-get install -y build-essential perl libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev librsvg2-dev patchelf
```

For other distributions, install the equivalent packages listed in the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

#### Run in development mode

```sh
git clone https://github.com/Schengatto/mailstore.git
cd mailstore
pnpm install
pnpm tauri dev
```

The first build compiles SQLCipher and OpenSSL and takes several minutes; later builds are
incremental.

#### Build an installer

```sh
pnpm tauri build --bundles nsis            # Windows: target/release/bundle/nsis/*.exe
pnpm tauri build --bundles appimage,deb    # Linux: target/release/bundle/{appimage,deb}/
```

## Configuration

### Choose where the archive lives

An archive is one folder:

```text
MailStore/
├── vault.json          key-derivation parameters and wrapped keys (no secret)
├── catalog.db          encrypted SQLCipher catalog
├── blobs/ab/<hash>.msb encrypted, compressed messages
└── .lock               marks the device that has the archive open
```

- Use a disk formatted as **exFAT** if you want to open the archive on both Windows and Linux.
  NTFS or ext4 work, but only on their native system.
- Keep the archive on media you control. Back it up by copying the whole folder while
  MailStore is closed; the copy stays encrypted.
- Only one device can open an archive at a time. If a device crashed, MailStore detects the
  stale lock after two minutes and asks before taking it over.

### Passphrase and recovery code

When you create an encrypted archive, MailStore asks for a passphrase and shows a recovery
code **once**. Write the code down on paper or store it in a password manager, away from the
archive disk. Without the passphrase and without the recovery code, nobody, the authors
included, can recover your mail.

The vault locks itself after 10 minutes without activity, and always when you close the app.

### Mail accounts

MailStore ships a catalog of known providers ([providers/catalog.toml](providers/catalog.toml)),
so you usually only type your email address:

| Sign-in method  | Providers                                                                              |
| --------------- | -------------------------------------------------------------------------------------- |
| OAuth (browser) | Gmail, Outlook.com, Microsoft 365                                                      |
| App password    | Gmail, Yahoo Mail, iCloud Mail, AOL Mail, Fastmail, Zoho Mail                          |
| Password        | GMX, WEB.DE, Zoho Mail, Libero, Virgilio, Tiscali, Alice / TIM, Aruba, any IMAP server |
| Local bridge    | Proton Mail, through [Proton Mail Bridge](https://proton.me/mail/bridge)               |

- **App passwords** are generated in your provider's security settings, usually after you
  turn on two-factor authentication. Prefer them to your main password.
- **Any other server** works through the generic IMAP entry: you enter host and port
  yourself. MailStore requires TLS (implicit TLS or STARTTLS).

Adding a provider to the catalog is a great first contribution; see the
[provider catalog guide](docs/architecture/provider-catalog.md).

### OAuth client ids (only when you build from source)

Google and Microsoft require each application to be registered. Client ids are never stored in
the repository: they are read **at compile time** from these environment variables.

| Variable                               | Provider                               |
| -------------------------------------- | -------------------------------------- |
| `MAILSTORE_OAUTH_MICROSOFT_CLIENT_ID`  | Outlook.com, Microsoft 365             |
| `MAILSTORE_OAUTH_GOOGLE_CLIENT_ID`     | Gmail (needs the secret below as well) |
| `MAILSTORE_OAUTH_GOOGLE_CLIENT_SECRET` | Gmail                                  |

Register a **desktop / public client** with the provider and allow the loopback redirect URI
`http://127.0.0.1/callback` (the port is chosen at sign-in time). Then build with the variables
set, for example:

```sh
export MAILSTORE_OAUTH_MICROSOFT_CLIENT_ID="<your client id>"
pnpm tauri build
```

A build without them works normally: OAuth sign-in is simply unavailable, and app passwords
remain an option for Gmail. See [docs/architecture/oauth.md](docs/architecture/oauth.md) for
the details.

### Local application data

Outside the archive, MailStore stores only a random device identifier, in the per-user
application data folder (for example `%APPDATA%\com.schengatto.mailstore` on Windows). No mail,
key or credential is ever written there.

## Repository layout

| Path                         | Content                                                      |
| ---------------------------- | ------------------------------------------------------------ |
| `crates/mailstore-vault`     | Key derivation, key slots, blob encryption                   |
| `crates/mailstore-store`     | Archive on disk: SQLCipher catalog, blob store, archive lock |
| `crates/mailstore-imap`      | Read-only IMAP session and sync engine                       |
| `crates/mailstore-providers` | Provider catalog and OAuth                                   |
| `crates/mailstore-core`      | Application services shared by every platform                |
| `crates/mailstore-parse`     | MIME parsing and text extraction                             |
| `crates/*-fake`              | Fake IMAP and OAuth servers for tests                        |
| `app/src-tauri`              | Tauri 2 desktop shell and IPC commands                       |
| `app/ui`                     | React + TypeScript user interface                            |
| `docs/architecture`          | Specifications of every format and component                 |

## Contributing

Contributions are welcome: code, reviews of the cryptographic design, provider entries,
documentation and bug reports. Start with [CONTRIBUTING.md](CONTRIBUTING.md), and please follow
the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

MailStore is dual-licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option. Unless you state otherwise, any contribution you submit for inclusion in this
project, as defined in the Apache-2.0 license, is dual-licensed as above, without any
additional terms or conditions.
