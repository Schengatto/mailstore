# OAuth sign-in

MailStore signs in to Gmail, Outlook.com and Microsoft 365 with OAuth2: authorization code
flow with PKCE, in the system browser, with a loopback redirect. It stores the tokens in the
archive catalog and hands a fresh access token to the IMAP layer, which presents it with
XOAUTH2 (`Credentials::OAuth2Bearer` in `crates/mailstore-imap/src/credentials.rs`).

This document is for a second implementer and for an auditor. The protocol pieces, the token
storage, the refresh service and the core sign-in (`authorize_oauth`, see
[Sign-in in core](#sign-in-in-core)) are proven end to end against a local fake authorization
server with TLS and the fake IMAP server.

## Flow

```text
shell                providers (authorize)             browser          authorization server
  |                        |                              |                     |
  |-- authorize() -------->|                              |                     |
  |                        | verifier, state (random)     |                     |
  |                        | authorization url            |                     |
  |<-- open_browser(url) --|                              |                     |
  |-- open url ------------------------------------------>|-- GET authorize --->|
  |                        |                              |<-- user consents ---|
  |                        |<-- GET 127.0.0.1:port/callback?code&state ---------|
  |                        | state check, code check      |                     |
  |                        |-- POST token url (code, verifier) over TLS -------->|
  |                        |<-- access token, refresh token, expiry -------------|
  |<-- TokenSet -----------|                              |                     |
  |                                                                             |
core: save_authorized() writes the TokenSet to the catalog (encrypted with it).
core: access_token() later returns a fresh access token and refreshes when needed.
```

`authorize` in `oauth/flow.rs` runs these steps in order and stops at the first failure:

1. Generate the PKCE verifier and the state.
2. Build the authorization URL with the redirect URI of the redirect object.
3. Call the `open_browser` closure with the URL. A failure is `BrowserLaunchFailed`.
4. Wait for the callback, passing the expected state to the redirect object.
5. Validate the callback.
6. Exchange the code for tokens (`CodeGrant`: code, redirect URI, verifier) with the same
   redirect URI and the same verifier.

The opener is a closure, so the providers crate does not depend on the shell. The shell is
expected to pass `|url| platform.open_authorization_url(url.as_str())`; no shell code calls
`authorize` yet.

Callback validation (`validate_callback`) checks in this order:

1. No `state` parameter: `StateMissing`.
2. `state` differs from the expected one (constant-time comparison): `StateMismatch`.
3. An `error` parameter: `AccessDenied` for `access_denied`, otherwise
   `AuthorizationRejected` with a code from a fixed list (`AuthorizationErrorCode`; any
   unknown value is `Other`).
4. No `code`, or an empty one: `MissingAuthorizationCode`.

## Crate ownership

| Crate                   | Owns                                                                                                                                                     |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mailstore-providers`   | `[provider.oauth]` catalog data and validation, `oauth/` (PKCE, state, authorization URL, callback validation, loopback redirect, token client, `authorize`) |
| `mailstore-store`       | `oauth_tokens` table access in the catalog: `OAuthTokenRecord`, `save_oauth_tokens`, `oauth_tokens`, `delete_oauth_tokens`                               |
| `mailstore-core`        | `access_tokens/`: `AccessTokens`, `TokenVault`, `SessionTokenVault`, `REFRESH_MARGIN`; `remote.rs`: `RemoteServices`; `oauth_login/`: `authorize_oauth`; `CoreError::ReauthorizationRequired`, `OAuth`, `OAuthRefreshTokenMissing`, `OAuthIdentityRejected` |
| `mailstore-oauth-fake`  | Test-only fake authorization server with TLS, fake browser and scripted token endpoint. Never a runtime dependency.                                      |
| `app/src-tauri`         | `PlatformServices::open_authorization_url`, with the Windows implementation; `IpcError::ReauthorizationRequired`, `OAuthFailed`, `OAuthRefreshTokenMissing`, `OAuthIdentityRejected` |

`mailstore-core` depends on `mailstore-providers` (and on `mailstore-imap`, `mailstore-store`
and `mailstore-vault`). `mailstore-providers` has no `mailstore-*` runtime dependency; the fake
server is a dev-dependency of `mailstore-providers` and `mailstore-core`.

## Catalog fields

The endpoints live in `providers/catalog.toml` under `[provider.oauth]`. The field table and
the validation rules are in `docs/architecture/provider-catalog.md`. Three shipped entries
carry them: `gmail` (client kind `google`), `outlook` and `microsoft365` (client kind
`microsoft`). Gmail adds the authorization parameters `access_type = "offline"` and
`prompt = "consent"`, so Google returns a refresh token.

The authorization URL carries these parameters: `response_type=code`, `client_id`,
`redirect_uri`, `scope` (the catalog scopes joined by a space), `state`, `code_challenge`,
`code_challenge_method=S256`, then the catalog `authorization_parameters`. The catalog
validation rejects an authorization parameter that would collide with one of the first seven.

## Client registrations and build environment

OAuth client ids are not in the repository. They are read at compile time with `option_env!`
by `ClientRegistry::from_build_environment()`:

| Variable                               | Used by                          |
| -------------------------------------- | -------------------------------- |
| `MAILSTORE_OAUTH_MICROSOFT_CLIENT_ID`  | Client kind `microsoft`          |
| `MAILSTORE_OAUTH_GOOGLE_CLIENT_ID`     | Client kind `google`             |
| `MAILSTORE_OAUTH_GOOGLE_CLIENT_SECRET` | Client kind `google`, with the id |

Rules:

- An empty value counts as absent.
- Google is configured only when both its id and its secret are present.
- Microsoft is a public client: it has no secret and sends none.
- The Google desktop client secret is not confidential by Google's own rules; it is still kept
  out of the repository and out of every log, and it is sent only in the token request body.
- There is no build script. Cargo records `option_env!` reads in the dependency information of
  the crate, so it rebuilds when a variable changes.
- A build without the variables compiles and runs. `client_for` then fails with
  `ClientNotConfigured` for that provider, so the UI can offer the app-password path where the
  catalog lists it.

Release builds set the variables from CI secrets. The registrations themselves (Microsoft app
registration, Google desktop client, Google verification) and the CI secrets are MAIL-37. The
workflows in `.github/workflows/` do not set the variables yet, so shipped builds have no
OAuth clients until MAIL-37 lands. The redirect URI to register is the IPv4 loopback address
with the path `/callback`; the port is chosen by the operating system at sign-in time.

The repository guard test `oauth_repository_guard.rs` fails when a text file in the repository
holds a real-looking Google client id (a digit run before the Google client id domain suffix)
or a Google client secret prefix.

## Loopback redirect

`LoopbackRedirect` (`oauth/loopback/`) implements the `AuthorizationRedirect` seam. One value
serves one sign-in: `wait_for_callback` consumes it, so the listener is dropped on return and
no second callback is accepted.

- Bind: a TCP listener on the IPv4 loopback address, port 0 (the operating system picks the
  port). A bind or address failure is `RedirectUnavailable`. The guard test fails when the
  loopback sources hold a wildcard or host-name address.
- Redirect URI: `http://127.0.0.1:{port}/callback`.
- Overall deadline: `CALLBACK_TIMEOUT`, 300 seconds, around the whole wait. Expiry is
  `CallbackTimeout`. `bind_with_timeout` takes another duration for tests.
- Concurrency: connections are served concurrently in a `JoinSet`, at most 8 in flight
  (`MAX_CONNECTIONS`). While 8 are in flight the listener stops accepting until one finishes.
  An accept error of kind connection aborted or connection reset is skipped; any other accept
  error is `RedirectUnavailable`.
- Per-connection request-head deadline: `HEAD_DEADLINE`, 2 seconds. A connection that sends no
  complete head in time gets `400` and does not delay the callback. After a reply, the
  connection is closed and drained for at most 200 ms.
- Head cap: 8 KiB (`HEAD_LIMIT`). A larger head gets `431`.
- Only the request line is parsed: `METHOD TARGET HTTP/1.x`, with the target starting with `/`.

Replies and what happens next:

| Request                                                                        | Reply | Listener                                        |
| ------------------------------------------------------------------------------ | ----- | ----------------------------------------------- |
| `GET /callback` whose single `state` equals the expected one                   | `200` | Returns the parameters and closes               |
| `GET /callback` with a missing, empty, wrong or repeated `state`               | `400` | Keeps waiting                                   |
| `GET /callback` with a repeated `code` or `error`                              | `400` | Keeps waiting                                   |
| Any other path                                                                 | `404` | Keeps waiting (browsers ask for `/favicon.ico`) |
| Any other method                                                               | `405` | Keeps waiting                                   |
| Head over 8 KiB                                                                | `431` | Keeps waiting                                   |
| Malformed request line, bad version, read failure, closed early, head deadline | `400` | Keeps waiting                                   |

The listener is given the expected state by `wait_for_callback(expected_state)`. Only a
callback that carries exactly that state, compared in constant time, ends the wait and gets the
`200` page. Any other callback gets `400` and is dropped, so a local process or a web page that
scans loopback ports cannot end a sign-in or make it fail: the wait lasts until the matching
callback or `CALLBACK_TIMEOUT`. Each sign-in binds a fresh port, so a genuine redirect never
carries another state. The flow still runs `validate_callback` on the returned parameters, so
the state check also holds for redirect implementations that do not filter.

The page is static and the same for every outcome. It echoes nothing from the request. Headers:
`Content-Type: text/html; charset=utf-8`, `Cache-Control: no-store`,
`Content-Security-Policy: default-src 'none'`, `Referrer-Policy: no-referrer`,
`Connection: close`. Body: "MailStore sign-in finished. You can close this tab and return to
MailStore."

## PKCE and state

- The verifier and the state are each 32 random bytes from the system generator
  (`getrandom`), encoded as base64url without padding: 43 characters. A generator failure is
  `RandomUnavailable`.
- The challenge is the base64url SHA-256 of the verifier, with method `S256`.
- The state comparison is constant-time.

## Token client

`TokenClient` (`oauth/token_client/`) is a small HTTPS client over `rustls` (ring provider,
safe default protocol versions) and `hyper`. `TokenClient::web_pki()` trusts the bundled web
roots; `with_root_certificates` trusts exactly the certificates given, for tests. There is no
switch to skip certificate checks, and the guard test fails when the OAuth sources mention one.

| Bound                  | Value                                                                              | Error                      |
| ---------------------- | ---------------------------------------------------------------------------------- | -------------------------- |
| Scheme                 | The token URL is checked as `https` with a host on every call                      | `InvalidEndpoint`          |
| Whole request          | `TOKEN_REQUEST_TIMEOUT`, 30 seconds (`with_timeout` overrides it)                  | `TokenEndpointTimeout`     |
| Response body          | 64 KiB (`MAX_RESPONSE_BYTES`)                                                      | `TokenResponseTooLarge`    |
| Redirects              | Not followed; a 3xx is an unexpected status                                        | `TokenEndpointStatus`      |
| `expires_in`           | Clamped to 365 days                                                                | none                       |

The request is a `POST` with `Content-Type: application/x-www-form-urlencoded`,
`Accept: application/json` and `Connection: close`.

- Exchange form: `grant_type=authorization_code`, `code`, `redirect_uri`, `code_verifier`,
  `client_id`, and `client_secret` for Google.
- Refresh form: `grant_type=refresh_token`, `refresh_token`, `client_id`, and `client_secret`
  for Google. No `scope`: the grant keeps its scope.

Response handling:

- `200`: JSON with `access_token`, `token_type`, and optional `expires_in`, `refresh_token`,
  `scope`. An empty access token or invalid JSON is `MalformedTokenResponse`. A `token_type`
  other than bearer (ASCII case-insensitive) is `UnexpectedTokenType`. An empty refresh token
  counts as absent.
- `400` or `401` with a JSON `error` field: `invalid_grant` is `InvalidGrant`;
  `invalid_request`, `invalid_client`, `unauthorized_client`, `unsupported_grant_type` and
  `invalid_scope` are `TokenEndpointRejected` with the matching `TokenErrorCode`; any other
  value is `TokenEndpointRejected(Other)`.
- Any other status, or a `400` or `401` without a parsable error field, is
  `TokenEndpointStatus` with the number. `error_description` is never read.
- Connect failure is `TokenEndpointUnreachable`, a TLS failure is `TokenEndpointTls`, an HTTP
  protocol failure is `TokenEndpointProtocol`.

## Storage and encryption

Tokens are stored in the `oauth_tokens` table of the archive catalog (schema v1, `0001.sql`):
`account_id` (primary key, `ON DELETE CASCADE`), `access_token` (not null), `refresh_token`
(null when the provider sent none), `expires_at` (unix seconds, null when unknown), `scope`
(default empty). One row per account. The table is `STRICT`.

The Catalog API (`mailstore-store`):

| Method                                    | Behaviour                                                         |
| ----------------------------------------- | ----------------------------------------------------------------- |
| `save_oauth_tokens(account, &record)`     | Insert, or replace all four columns of the account row (rotation) |
| `oauth_tokens(account)`                   | `Option<OAuthTokenRecord>`; `None` when the account has no tokens |
| `delete_oauth_tokens(account)`            | `true` when a row existed                                         |

`OAuthTokenRecord` holds both tokens as `SecretString`; its `Debug` output hides them.

The catalog is encrypted with the vault catalog key, so in encrypted mode the tokens are
encrypted at rest and no token byte is in the catalog file. A plaintext vault stores them in
clear text: that is the cost of the plaintext mode (see `docs/architecture/catalog.md`).

`SessionTokenVault` (`mailstore-core`) is the `TokenVault` over the vault session. It is bound
to the `ArchiveId` it was created for: the sign-in plan records it when it reads the archive,
and a sync lease supplies it for refresh saves. Each call locks the shared session, takes
`session.archive()` (`VaultLocked` first, then `NoArchiveOpen`), fails with `VaultLocked` when
the open archive has another id (the user locked and opened a different archive meanwhile),
opens the catalog of the open archive, runs one statement and drops
everything. No lock is held across an `.await`, and no request is sent while the session is
locked by the call. `save` first calls `ArchiveAccess::ensure_writable`, like every other
catalog write: once another device has taken the archive lock, it fails with
`ArchiveLockLost` and writes nothing. `load` has no such check.

## Refresh policy

`AccessTokens::access_token(vault, account, client)` returns an access token that is fresh:

1. Load the record. No record: `ReauthorizationRequired`.
2. Fresh when `expires_at - now >= REFRESH_MARGIN` (300 seconds, so a token exactly at the
   margin is fresh). Return it with no network call.
3. Otherwise take the single `refresh_lock` (one for all accounts), reload the record, and
   test freshness again: another caller may have refreshed meanwhile.
4. Still stale: no refresh token is `ReauthorizationRequired`; otherwise call
   `TokenClient::refresh`.
5. `InvalidGrant` from the server is `ReauthorizationRequired`; any other `OAuthError` is
   `CoreError::OAuth`.
6. Build the new record and save it before returning the token.

Rules of the new record:

- The access token and `expires_at = now + expires_in` come from the response.
- Rotation: a refresh token in the response replaces the stored one; when the response has
  none, the previous refresh token is kept.
- The scope is the one in the response, or the previous one when there is none.
- An unknown expiry (`expires_at` null) is never fresh: the token is refreshed on every call
  rather than trusted for an unknown lifetime.

The one lock exists so that two callers do not both spend the same rotating refresh token: the
second would get `invalid_grant`. `save_authorized` takes the same lock, so a new sign-in waits
for an in-flight refresh and is not overwritten by it.

While the vault is locked, `load` and `save` fail with `VaultLocked`, and no request is sent.
When the vault locks during a refresh, the save fails with `VaultLocked` and the new token is
not returned. When the archive lock is lost before the save, the save fails with
`ArchiveLockLost` and the new token is not returned either.

## Sign-in in core

`authorize_oauth(OAuthLogin { session, providers, remote, open_url }, request)` in
`crates/mailstore-core/src/oauth_login/` signs an account in and returns it as
`accounts::get` does (`AccountSummary`). The shell wraps it in the `accounts_authorize_oauth`
command. An OAuth account is an account without a `credentials` row.

`OAuthLoginRequest` is `New { provider_id, display_name, username }` or
`Existing { account }`. The steps:

1. **Validate** under the session mutex (`validate.rs`). The vault must be unlocked
   (`VaultLocked`). `New`: the provider exists (`UnknownProvider`), lists `oauth2` and has
   `[provider.oauth]` (`InvalidInput(AuthMethod)`), has an `[provider.imap]` server
   (`InvalidInput(Server)`), and the display name and username follow the `accounts_create`
   rules. `Existing`: the account exists (`AccountNotFound`), has no password row
   (`InvalidInput(AuthMethod)`: converting a password account is out of scope), and its
   provider offers OAuth.
2. **Client**: `remote.clients.client_for(provider)`; a missing registration is
   `OAuth(ClientNotConfigured)`.
3. **Authorize** outside the mutex: `authorize(client, remote.tokens.token_client(),
   LoopbackRedirect::bind(), open_url)`.
4. **Refresh token**: a grant without one is `OAuthRefreshTokenMissing`. Nothing is saved:
   the account could not sync once the access token expires.
5. **Identity check** (`identity.rs`): `ReadOnlySession::open` with
   `Credentials::OAuth2Bearer { username, access_token }`, then `logout`. Nothing else is sent,
   so the server state is never changed. `AuthenticationFailed` is `OAuthIdentityRejected`:
   the token belongs to another mailbox than the username. Any other IMAP error is
   `CoreError::Imap(ImapFailure)`.
6. **Save** under the session mutex, after `ensure_writable`. `New`: one transaction creates
   the account row and the `oauth_tokens` row (`Catalog::create_oauth_account`). `Existing`:
   `AccessTokens::save_authorized` through a `SessionTokenVault`, which waits for an in-flight
   refresh and replaces the stored tokens.

Tokens are persisted only after both the identity check and `ensure_writable` passed. The
session mutex is never held across the browser consent or a network call: the future returned
by `authorize_oauth` is `Send`, as Tauri async commands need. When the vault locks between
consent and save, the save fails with `VaultLocked` and the tokens are dropped.

The shell builds one `RemoteServices { clients, tokens, imap_trust }` at startup and shares it
between sign-in and sync, so both use the same `AccessTokens` and its single refresh lock.
Before each sync of an OAuth account, `run_sync` asks `AccessTokens::access_token` for a fresh
token, which refreshes it when needed.

## Errors

`OAuthError` (`mailstore-providers`) is `#[non_exhaustive]`. No variant holds a token, a code, a
URL or text sent by the server.

| Variant                               | Raised when                                                          |
| ------------------------------------- | -------------------------------------------------------------------- |
| `OAuthNotOffered`                     | The provider has no `[provider.oauth]` table                         |
| `ClientNotConfigured(kind)`           | The build has no client registration for the client kind             |
| `RandomUnavailable`                   | The system random generator failed                                   |
| `RedirectUnavailable`                 | The loopback listener could not bind, or accept failed for good      |
| `BrowserLaunchFailed`                 | The `open_browser` closure returned an error                         |
| `CallbackTimeout`                     | No callback within `CALLBACK_TIMEOUT`                                |
| `StateMissing`                        | The callback has no `state`                                          |
| `StateMismatch`                       | The callback `state` is not the expected one                         |
| `AccessDenied`                        | The callback `error` is `access_denied`                              |
| `AuthorizationRejected(code)`         | Another callback `error`                                             |
| `MissingAuthorizationCode`            | The callback has no usable `code`                                    |
| `InvalidEndpoint`                     | The authorization or token URL does not parse or is not https        |
| `TokenEndpointUnreachable`            | TCP connect failed                                                   |
| `TokenEndpointTls`                    | TLS setup or handshake failed                                        |
| `TokenEndpointProtocol`               | The HTTP exchange failed                                             |
| `TokenEndpointTimeout`                | The token request exceeded its timeout                               |
| `TokenEndpointStatus(status)`         | Unexpected status, or a `400` or `401` without a parsable error      |
| `TokenEndpointRejected(code)`         | The token endpoint returned a standard error code other than `invalid_grant` |
| `InvalidGrant`                        | The token endpoint returned `invalid_grant`                          |
| `TokenResponseTooLarge`               | The response body is over 64 KiB                                     |
| `MalformedTokenResponse`              | Invalid JSON or an empty access token                                |
| `UnexpectedTokenType`                 | `token_type` is not bearer                                           |

`CoreError` adds `ReauthorizationRequired` ("the account must be authorized again"),
`OAuth(OAuthError)`, `OAuthRefreshTokenMissing` and `OAuthIdentityRejected`. The IPC layer maps
them to `IpcError` codes `ReauthorizationRequired`, `OAuthFailed` (every `OAuthError`),
`OAuthRefreshTokenMissing` and `OAuthIdentityRejected`. `VaultLocked`, `NoArchiveOpen` and `CoreError::Store` map
as for any other command (see `docs/architecture/ipc.md`). The UI sees only these codes, never
the detail.

## Redaction

- Access tokens, refresh tokens, authorization codes, states, verifiers and the Google client
  secret are `SecretString` values, or newtypes over one, from the moment they are created.
- `Debug` of `PkceVerifier`, `AuthorizationState`, `AuthorizationCode` prints the type name
  only. `AuthorizationUrl`, `CallbackParameters`, `TokenSet`, `TokenClient`, `OAuthClient`,
  `ClientRegistry` and `OAuthTokenRecord` print flags, the host or the kind, never a value.
- `OAuthError` and `CoreError` messages are fixed text. `error_description` and any server text
  are dropped.
- The system browser opener in the shell maps any plugin failure to the fixed message "system
  browser could not be opened", and refuses a URL that does not start with `https://`. The
  refusal message does not contain the URL.
- Nothing logs a URL, a callback or a token.

## Tests

| Requirement                                              | Tests                                                                                                                                         |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Catalog fields and validation                            | `crates/mailstore-providers/tests/catalog_oauth.rs`                                                                                           |
| PKCE and state                                           | `tests/oauth_pkce.rs`, and the unit tests in `src/oauth/pkce.rs`                                                                              |
| Client registry and build environment                    | `tests/oauth_client_ids.rs` (`build_without_environment_reports_not_configured`, `google_without_secret_is_not_configured`)                  |
| Full sign-in against the fake server                     | `tests/oauth_flow.rs` (`authorize_exchanges_code_for_tokens`, `microsoft_exchange_carries_no_client_secret`)                                   |
| Foreign or missing state never reaches the token endpoint | `oauth_flow.rs` (`callback_with_foreign_state_never_reaches_the_token_endpoint`, `callback_without_state_never_reaches_the_token_endpoint`) |
| State check in the flow, for redirects that do not filter | unit tests in `src/oauth/callback.rs`                                                                                                         |
| Forged callbacks get `400` and the wait continues        | `oauth_loopback.rs` (`forged_callback_with_foreign_state_gets_bad_request_and_keeps_waiting`, `forged_callback_without_state_gets_bad_request_and_keeps_waiting`, `callback_with_empty_or_truncated_state_is_rejected`, `duplicated_parameters_get_bad_request_and_keep_waiting`, `only_forged_callbacks_end_in_timeout`) |
| PKCE verifier mismatch at the server                     | `oauth_flow.rs` (`pkce_verifier_mismatch_is_rejected`)                                                                                         |
| Denied sign-in, other authorization errors               | `oauth_flow.rs` (`access_denied_is_rejected`, `other_authorization_error_is_typed`)                                                            |
| Callback timeout, browser failure                        | `oauth_flow.rs` (`callback_timeout_is_rejected`, `browser_launch_failure_is_reported`)                                                         |
| Loopback binding, replies, single callback               | `tests/oauth_loopback.rs`                                                                                                                      |
| Idle connection does not delay the callback              | `oauth_loopback.rs` (`idle_connection_does_not_delay_the_callback`)                                                                            |
| Token client bounds, errors and rotation                 | `tests/oauth_token_client.rs`                                                                                                                  |
| No secret in `Debug` or error text                       | `tests/oauth_redaction.rs`, `core_error_messages_hide_tokens`, `record_debug_hides_tokens`, `authorization_url_debug_hides_query`            |
| Repository guards (client id, secret prefix, certificate checks, loopback address) | `tests/oauth_repository_guard.rs`                                                                                          |
| Token storage                                            | `crates/mailstore-store/src/catalog/oauth_tokens/tests.rs`                                                                                     |
| No token bytes in the encrypted catalog file             | `oauth_tokens/tests/leak.rs` (`encrypted_catalog_file_has_no_token_bytes`; `plaintext_catalog_file_exposes_token_bytes` documents the plaintext mode) |
| Refresh, margin, rotation, reauthorization               | `crates/mailstore-core/tests/access_tokens.rs`                                                                                                 |
| One refresh for concurrent callers                       | `concurrent_callers_share_one_refresh`, `reauthorization_waits_for_an_inflight_refresh`                                                        |
| Core sign-in, identity check, nothing saved on failure   | `crates/mailstore-core/tests/oauth_login.rs` (`consent_creates_oauth_account`, `deny_is_access_denied`, `missing_refresh_token_saves_nothing`, `identity_rejected_saves_nothing`, `existing_account_tokens_replaced`, `existing_password_account_rejected`, `password_only_provider_rejected`, `locked_before_save_is_vault_locked`) |
| Sign-in futures are `Send`                               | `oauth_login.rs` (`sign_in_futures_are_send`: `authorize_oauth`, `authorize`, `access_token`)                                                  |
| Locked vault                                             | `locked_vault_fails_without_a_request`                                                                                                         |
| Browser opener                                           | `app/src-tauri/src/platform/windows.rs` (`refuses_non_https_url`, `refusal_message_never_contains_the_url`)                                    |

## iOS seam

`AuthorizationRedirect` is the platform seam of the sign-in. The loopback listener is the
desktop implementation. The iOS implementation (milestone M3) will use
`ASWebAuthenticationSession` with a custom URL scheme and return the same `CallbackParameters`;
state and code validation, the token client, storage and refresh stay shared. Only the
`PlatformServices` implementations differ per target: `WindowsPlatform` opens the URL with the
Tauri opener; the Linux implementation is milestone M2.
