# Provider catalog

The provider catalog is a TOML file mapping email domains and authentication methods to IMAP
servers. It is embedded into the binary at build time and loaded at runtime by
`mailstore-providers`.

This document is for a second implementer and for an auditor.

## File location

`providers/catalog.toml` in the repository root. At build time, the crate `mailstore-providers`
embeds the file as a string constant `EMBEDDED_CATALOG` in `src/catalog/mod.rs` via
`include_str!()`. Every binary carries the same catalog; it is read via `ProviderCatalog::embedded()`.

## Schema

The file is TOML. The top-level array of tables is `[[provider]]`. Each entry is validated and
must not be empty (a file with `provider = []` is rejected with `CatalogError::Schema`).

| Field           | Type             | Required      | Notes                                                                                                                                                                                                 |
| --------------- | ---------------- | ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`            | string           | Yes           | Must start with lowercase letter, contain only `a-z`, `0-9`, `_`. Must not repeat.                                                                                                                    |
| `display_name`  | string           | Yes           | Human-readable name, not blank.                                                                                                                                                                       |
| `domains`       | array of strings | No            | Email domains (e.g., `["gmail.com"]`). Each is a lowercase host name with 2+ labels, must not repeat across providers. If present and an `imap` server is listed, domains are indexed for resolution. |
| `imap`          | table            | No            | IMAP server configuration. If domains are listed, `imap` is required.                                                                                                                                 |
| `imap.host`     | string           | Yes if `imap` | Lowercase host name, 1–253 characters, each label 1–63 characters, alphanumeric and `-` only, no leading/trailing `-`.                                                                                |
| `imap.port`     | integer          | Yes if `imap` | 1–65535.                                                                                                                                                                                              |
| `imap.security` | string           | Yes if `imap` | Either `"tls"` (port 993) or `"starttls"` (port 143). Plaintext is never allowed.                                                                                                                     |
| `auth_methods`  | array of strings | Yes           | One or more of `"password"`, `"app_password"`, `"oauth2"`. Must not repeat.                                                                                                                           |
| `help_url`      | string           | No            | If present, must be an https URL with a host (e.g., `https://support.example.com/imap`). If the entry has an `imap` server, `help_url` is required.                                                   |

Example entry (from `providers/catalog.toml`):

```toml
[[provider]]
id = "gmail"
display_name = "Gmail"
domains = ["gmail.com", "googlemail.com"]
auth_methods = ["oauth2", "app_password"]
help_url = "https://support.google.com/mail/answer/7126229"

[provider.imap]
host = "imap.gmail.com"
port = 993
security = "tls"
```

## Validation

Each provider entry is validated by `validate_provider()` in `src/catalog/validation.rs`.
Violations raise `CatalogError::InvalidEntry { id, problem }` or `CatalogError::DuplicateId` /
`CatalogError::DuplicateDomain`.

| Rule                   | Triggered by                          | Error                                                                                               |
| ---------------------- | ------------------------------------- | --------------------------------------------------------------------------------------------------- |
| ID format              | Non-matching pattern                  | `InvalidId`                                                                                         |
| Display name empty     | Blank or whitespace only              | `BlankDisplayName`                                                                                  |
| Domain format          | Not a 2+ label host name              | `InvalidDomain(domain)`                                                                             |
| Domains without server | Domains listed but no IMAP            | `DomainsWithoutServer`                                                                              |
| Host format            | Not a lowercase host name             | `InvalidHost(host)`                                                                                 |
| Auth methods missing   | Empty `auth_methods`                  | `NoAuthMethods`                                                                                     |
| Auth method duplicate  | Same method listed twice              | `RepeatedAuthMethod(method)`                                                                        |
| Help URL not https     | Present but not https                 | `InsecureHelpUrl(url)`                                                                              |
| Help URL required      | IMAP server present but no `help_url` | Error on write; test `every_entry_with_a_server_has_a_help_url` enforces it on the shipped catalog. |
| Duplicate ID           | ID appears in two entries             | `CatalogError::DuplicateId(id)`                                                                     |
| Duplicate domain       | Domain appears in two entries         | `CatalogError::DuplicateDomain(domain)`                                                             |

## Resolution

The catalog maps email addresses to providers for authentication.

**Domain resolution (case-insensitive, longest-match):** `ProviderCatalog::resolve_domain(domain)`
normalizes the input: trim, strip trailing `.`, convert to lowercase. It then looks up the domain
in the index built at load time. No exact match returns `None`.

**Email resolution:** `ProviderCatalog::resolve_email(address)` extracts the domain part via
`rsplit_once('@')` (the rightmost `@` separates local from domain), then calls `resolve_domain`.

**Direct lookup:** `ProviderCatalog::by_id(id)` returns the provider entry by id.

**All providers:** `ProviderCatalog::providers()` returns all entries in catalog order.

## Auth method order

Auth methods in `auth_methods` are listed in preference order: earlier entries are preferred. The
usual order is `oauth2` > `app_password` > `password`. This is a convention, not enforced by the
schema; callers MUST respect the order.

## Adding a provider

1. Edit `providers/catalog.toml`: add a `[[provider]]` section with `id`, `display_name`,
   `domains`, `imap`, `auth_methods`, and `help_url` (required if `imap` is present).

2. If the provider owns a headline domain (a primary domain like `example.com`, not a regional
   variant like `example.fr`):
   - Add the domain to the `DOMAIN_OWNERS` array in
     `crates/mailstore-providers/tests/embedded_catalog.rs` as `("domain", "id")`.

3. Add the provider id to the `INITIAL_IDS` array in the same test file, in the same position
   as the entry in `DOMAIN_OWNERS` (or at the end if no headline domain).

4. Run `cargo test -p mailstore-providers` from the repository root. All tests must pass,
   including `lists_every_initial_provider` and `resolves_definition_of_done_domains`.

5. Run `pnpm spell` from the repository root. For each flagged identifier (provider name, domain,
   etc.) that is a real term, add it to `cspell-words.txt`. Sort the file:
   `LC_ALL=C sort -u -o cspell-words.txt cspell-words.txt`.

6. Commit the change with a message like `feat(providers): add provider_id` or
   `docs(providers): update provider_id`.
