# IMAP session

How the app talks to a mail server without ever changing it. Implemented by the
`mailstore-imap` crate (`ReadOnlySession`), tested against `mailstore-imap-fake`. Where this
text and the code disagree, the code is the source of truth; report the difference.

## Purpose

`ReadOnlySession` is the only IMAP entry point of the app. It wraps `async-imap`, exposes
read operations only and keeps the client private. The sync engine (`sync-engine.md`) builds on it.

## Allowed commands

| Method                             | Wire command                                                                          |
| ---------------------------------- | ------------------------------------------------------------------------------------- |
| `ReadOnlySession::open`            | TCP connect, TLS, greeting, then `LOGIN` or `AUTHENTICATE XOAUTH2`                    |
| `list_folders`                     | `LIST "" *`                                                                           |
| `examine(folder)`                  | `EXAMINE "folder"`; returns `FolderState` (UIDVALIDITY, UIDNEXT, EXISTS)              |
| `status(folder)`                   | `STATUS folder (MESSAGES UIDNEXT UIDVALIDITY)`                                        |
| `search_uids(range)`               | `UID SEARCH UID first:last` or `UID first:*`; result filtered to the range, ascending |
| `search_lowest_uids(range, limit)` | same command; keeps only the lowest `limit` UIDs of the range, ascending              |
| `fetch_message(uid)`               | `UID FETCH uid (UID FLAGS BODY.PEEK[])`                                               |
| `logout`                           | `LOGOUT`                                                                              |
| STARTTLS mode                      | one raw `STARTTLS`                                                                    |

`list_folders`, `examine` and `search_uids` send their command with `run_command` and read
the replies up to their own tagged completion (`session/reply.rs`). `async-imap` 0.12 stops at
the tagged line without checking its status, and returns success when the stream ends early.
Reading the tag here makes a `NO` give `Rejected`, a `BAD` give `Protocol`, and a stream that
ends before the tagged reply (for example `* BYE` and a clean close) give `ConnectionClosed`.
A folder name with a CR or LF is refused as `Protocol` before anything is sent; otherwise it
is sent quoted, with `\` and `"` escaped. The source guard allows these three raw commands
and `STARTTLS` by their exact text, and no other.

`search_uids` collects UIDs into a set as each `* SEARCH` line arrives and drops any UID
outside the requested range. A server that repeats UIDs, or sends UIDs outside the range, cannot
make one search hold more UIDs than its range contains. `search_lowest_uids(range, limit)` also
drops the highest UID each time the set grows past `limit`, so it never holds more than `limit`
UIDs, an open range (`first:*`) included. `search_uids` is `search_lowest_uids` with no limit.

## Reply limit

`read_tagged_reply` adds up the raw size of every untagged response of one command: the bytes of
the parsed line, not the `async-imap` read block that holds it (`line_length`). Once the
total goes over `MAX_REPLY_BYTES` (16 MiB), the command fails with `Protocol` and the rest of
the reply is not read, so the session is unusable afterwards. This bounds `LIST`, `EXAMINE`,
`UID SEARCH` and `UID FETCH`, including a server that sends untagged lines without end: the
inactivity timeout never fires while bytes keep arriving, but the limit does. One response on
its own is bounded only by the `async-imap` read buffer limit (512 MiB). `STATUS` and `LOGOUT`
read through `async-imap` and are not covered by this limit.

`fetch_message` reads through `read_reply_with_payload` (`session/reply.rs`), whose callback
tells the loop whether a line is the payload. The first `* n FETCH` with `UID <uid>` and a
`BODY[]` literal is the payload and costs nothing, so a message larger than 16 MiB still
archives; one message is bounded by the 512 MiB read buffer. Every other untagged line (other
UIDs, a second FETCH of the same UID, `EXISTS`, `EXPUNGE`) spends the budget. No untagged line
of a fetch reaches the `async-imap` unsolicited channel. A tagged `NO` maps to `Rejected`.

`UidRange::starting_at` and `between` reject a first UID of 0 or `last < first`. A folder is
`selectable == false` when it has `\NoSelect` or `\NonExistent`. Nothing else exists: no
`SELECT`, `STORE`, `COPY`, `MOVE`, `APPEND`, `EXPUNGE`, `CREATE`, `DELETE`, `RENAME`,
`IDLE`, `CLOSE`, and no body fetch without `PEEK`.

## Why EXAMINE, not SELECT

`EXAMINE` opens a mailbox read-only, and `BODY.PEEK[]` does not set `\Seen`. A client bug
therefore cannot change the mailbox.

## Transport and trust

- There is no plaintext mode. `TlsMode::Tls` is implicit TLS; `TlsMode::StartTls` upgrades
  after the greeting. A refused `STARTTLS` is fatal (`StartTlsRejected`); there is no
  fallback to an unencrypted session.
- `TlsTrust::web_pki()` trusts the `webpki-roots` set, the same on every OS.
- `TlsTrust::with_root_certificates(certificates)` trusts only the given roots (fake server
  CA in tests, a self-signed bridge certificate).
- Certificate and host name verification are never disabled. No API relaxes them, and the
  source guard rejects `dangerous`, `ServerCertVerifier`, `NoVerifier` and `danger`.

## Timeouts

| Field                  | Default | Legacy origin     | Scope                                                   |
| ---------------------- | ------- | ----------------- | ------------------------------------------------------- |
| `Timeouts::handshake`  | 15 s    | `greetingTimeout` | One deadline around connect, TLS, greeting and STARTTLS |
| `Timeouts::inactivity` | 30 s    | `socketTimeout`   | Each read and each write, below TLS                     |

Expiry gives `ImapError::Timeout`. A slow download does not time out while bytes flow.
Sign-in runs under the inactivity timeout only.

## Cancel

Cancel means drop. Dropping the in-flight future or the `ReadOnlySession` closes the socket.
After a cancelled command the session is unusable. The session has no cancellation token. The
sync engine cancels with `SyncCancel` (`sync-engine.md`), which drops the in-flight future.

## Design defaults (open questions Q1-Q5)

The design was marked reviewed without changes, so the defaults stand:

1. No plaintext IMAP. A local bridge uses `StartTls` with `with_root_certificates`.
2. Production trust is `webpki-roots`, not the OS store.
3. XOAUTH2 SASL lives here; MAIL-36 only acquires and refreshes tokens.
4. The full account walk is the MAIL-31 definition of done; MAIL-32 repeats the invariant.
5. Estimate stays at 5 story points.

## Credentials

`Credentials` is `Password { username, password }` or `OAuth2Bearer { username,
access_token }`. Secrets are `SecretString`; errors never contain them.

- `Password` sends `LOGIN`; `OAuth2Bearer` sends `AUTHENTICATE XOAUTH2` with the SASL
  response `user=<username>\x01auth=Bearer <access_token>\x01\x01`, sent once.
- `NO` or `BAD` to either becomes `AuthenticationFailed(text)`.

## `ImapError`

| Variant                | When                                                              |
| ---------------------- | ----------------------------------------------------------------- |
| `InvalidServerName`    | the host is not a valid TLS server name                           |
| `TlsConfiguration`     | rustls rejects the config or a root certificate                   |
| `Connect`              | TCP connect failed                                                |
| `Tls`                  | TLS handshake failed, including certificate rejection             |
| `StartTlsRejected`     | server answered `STARTTLS` with `NO` or `BAD`                     |
| `Timeout`              | handshake deadline, or the inactivity timer, including during TLS |
| `ConnectionClosed`     | EOF before the greeting or before a tagged reply; connection lost |
| `AuthenticationFailed` | `LOGIN` or `AUTHENTICATE` answered `NO` or `BAD`                  |
| `InvalidUidRange`      | `UidRange` built with first 0 or last before first                |
| `MissingUidValidity`   | `EXAMINE` reply has no UIDVALIDITY                                |
| `MissingBody`          | `UID FETCH` completed `OK` with no body for the requested UID     |
| `Rejected`             | tagged `NO` to `LIST`, `EXAMINE`, `STATUS`, UID SEARCH or FETCH   |
| `Transport`            | I/O error on an open connection other than `TimedOut`             |
| `Protocol`             | `BAD`, parse or validation error, reply over `MAX_REPLY_BYTES`    |

## Fake server for tests

`mailstore-imap-fake` is dev-only and does not depend on `mailstore-imap`.

- `FakeImapServer::start(FakeScript)` listens on `127.0.0.1:0`; read `address()`,
  `ca_certificate()` (feed it to `TlsTrust::with_root_certificates`) and `commands()`.
- `FakeScript::new(ListenMode, FakeAccount)` models the account: `FakeAccount::new(user,
password)`, `with_access_token`, `with_folder(FakeFolder::new(name, uid_validity)
.with_message(uid, raw).with_flags(uid, ..).not_selectable())`.
- `ListenMode` is `ImplicitTls` or `StartTls`.
- `FakeScript::with_fault(Fault)`: `RefuseStartTls`, `SilentGreeting`, `StallOn(verb)`,
  `OmitUidNext` (EXAMINE and STATUS leave out `UIDNEXT`), `StallExamineOf(folder)`,
  `StallFetchOf(uid)`, `RejectExamineOf(folder)` (`NO` on EXAMINE), `RejectFetchOf(uid)` (`NO`
  on that UID's fetch), `EmptyBodyFor(uid)` (fetch completes
  with no message), `RejectList` (`NO` on LIST), `RejectSearchOf(folder)` (`NO` on UID SEARCH
  while that folder is selected), `CloseDuringExamineOf(folder)` and
  `CloseDuringSearchOf(folder)` (`* BYE`, then a clean close instead of the reply),
  `FloodSearchOf(folder)` (2000 extra `* SEARCH` lines of repeated and out-of-range UIDs before
  the real reply), `EndlessSearchOf(folder)`, `EndlessList` and `EndlessFetchOf(uid)` (untagged
  `* SEARCH`, `* LIST` or `* 1 FETCH (UID 4000000000 FLAGS ())` lines without end, until the
  client hangs up). `FakeFolder::with_uid_next(n)`
  reports a UIDNEXT of at least `n`.
- `read_only_violations(&commands)` is the oracle: it returns one message per recorded
  command with a verb outside the allowlist, a body fetch without `PEEK`, or credentials
  sent before TLS. Assert it is empty.
- Shared helpers: `crates/mailstore-imap/tests/support/mod.rs`.

## Source guard

`crates/mailstore-imap/tests/source_guard.rs` reads every Rust file under
`crates/mailstore-imap/src` as text. It fails on a mutating `.method(` or `::method(` call,
a `uid_fetch` call (it bypasses the reply limit), `BODY[`, `BINARY[`, `RFC822`, an exposed
`inner`, a raw `run_command` outside `ALLOWED_RAW_COMMANDS` (`STARTTLS`, `LIST`, `EXAMINE`,
`UID SEARCH`, `UID FETCH`), a `FETCH_ITEMS` other than `(UID FLAGS BODY.PEEK[])` in
`session/messages.rs`, or a relaxed-verification pattern. `Session<` may appear only in `credentials.rs` and
`session/mod.rs`. After any change in `src`, run `cargo test -p mailstore-imap --test source_guard`.
