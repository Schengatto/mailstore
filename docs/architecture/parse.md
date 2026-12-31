# MIME parsing

`mailstore-parse` turns raw RFC 5322 bytes into the values the archive stores and the UI
shows. `mailstore_core::MimeAnalyzer` adapts it to the store traits. This page is the
contract of both.

## Purpose and dependency rule

- `mailstore-parse` is pure: bytes in, values out. It reads no files, opens no sockets and
  holds no state.
- It depends on `mail-parser` (with `full_encoding`), `encoding_rs` and `base64`. It depends
  on no other workspace crate.
- `mailstore-core` depends on `mailstore-parse` and `mailstore-store`. `MimeAnalyzer` lives in
  `mailstore-core`, so `mailstore-store` still does not parse MIME.
- Callers never write parsed values (body text, HTML, attachment bytes, names) outside the
  vault. Temporary files are out of scope here (MAIL-45, MAIL-56).

## Public API

```rust
pub struct ParsedMail<'raw> { /* private */ }

impl<'raw> ParsedMail<'raw> {
    pub fn parse(raw: &'raw [u8]) -> Self;
    pub fn summary(&self) -> MailSummary;
    pub fn content(&self) -> MessageContent;
    pub fn attachments(&self) -> Vec<AttachmentInfo>;
    pub fn attachment_bytes(&self, index: usize) -> Option<Cow<'_, [u8]>>;
}

pub fn decode_text(bytes: &[u8], declared_charset: Option<&str>) -> String;
pub fn safe_file_name(untrusted: &str) -> String;

pub const MAX_BODY_TEXT_BYTES: usize;
pub const MAX_INLINED_BYTES: usize;
```

- `parse` never fails and never returns an error. Input that is not a message yields a
  `ParsedMail` whose accessors return defaults: an empty `MailSummary`, an empty
  `MessageContent`, no attachments and `None` bytes.
- `MailSummary` has `message_id`, `subject`, `from_address`, `to_addresses`,
  `cc_addresses`, `sent_at`, `has_attachments` and `body_text`. Its `Default` is empty.
- `MessageContent` has `body_text`, `body_html: Option<String>` and `attachments`. It is for
  the content view. It is computed on demand and never stored.
- `AttachmentInfo` has `index`, `file_name`, `content_type` and `size`. `index` is the
  position in the listed attachments and is the argument of `attachment_bytes`. `file_name`
  is `unnamed` when the part has none. `content_type` is lowercase `type/subtype`, or
  `application/octet-stream` when absent or malformed. `size` is the decoded size.
- `attachment_bytes` returns the transfer-decoded bytes of one listed attachment, or `None`
  for an index out of range. The `Cow` borrows from the `ParsedMail`, because `mail-parser`
  ties decoded bytes to the message borrow. Copy them if they must outlive it.
- `decode_text` is the single charset routine. Bodies use it, and so will the MAIL-39 text
  attachments.

## Charset rule

`decode_text(bytes, declared_charset)`:

1. Resolve the declared label with `encoding_rs::Encoding::for_label_no_replacement`, after stripping
   surrounding whitespace and quotes.
2. An absent, unknown or replacement label means UTF-8. The replacement labels
   (`iso-2022-kr`, `iso-2022-cn`, `hz-gb-2312` and aliases) would otherwise decode the whole
   text to a single U+FFFD.
3. A declared non-UTF-8 charset decodes with that charset. It never retries.
4. A UTF-8 decode (declared or assumed) of malformed bytes falls back to windows-1252 for the
   whole text. The trigger is malformed input, not a literal U+FFFD in valid UTF-8.

`encoding_rs` is the WHATWG implementation, so a declared `iso-8859-1` decodes as
windows-1252, as a browser would. Header encoded-words (`=?charset?...?=`) are decoded by
`mail-parser`, not by `decode_text`.

## Summary mapping

`ParsedMail::summary` fills `MailSummary`. `MimeAnalyzer` splits it into `MessageMetadata`
and `MessageText`.

| Field                          | Source                                                                           | Notes                                                                                  |
| ------------------------------ | -------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `subject`                      | `Subject` with encoded-words decoded                                             | `""` when absent. The store keeps `""`, not NULL.                                      |
| `from_address`                 | first mailbox of `From`, address only                                            | `""` when absent. The display name is dropped.                                         |
| `to_addresses`, `cc_addresses` | every mailbox of `To` or `Cc`, groups flattened, addresses only                  | Order and case kept. A mailbox without an address is skipped.                          |
| `message_id`                   | `Message-ID`, stored with angle brackets (`<id>`)                                | `None` when absent. The brackets match the legacy archive and imported rows.           |
| `sent_at`                      | `Date` as a Unix timestamp                                                       | `None` when absent or invalid. There is no fallback to `Received`.                     |
| `has_attachments`              | at least one listed attachment                                                   | An inline part with a `Content-ID` and no `attachment` disposition is not listed.      |
| `body_text`                    | every text body part in order, joined with `\n`, capped at `MAX_BODY_TEXT_BYTES` | `text/plain` as decoded. `text/html` goes through `html_to_text`. Media parts skipped. |
| `attachments_text`             | always `""`                                                                      | Filled by MAIL-39.                                                                     |

An HTML-only message gets searchable `body_text` from its HTML. The cap truncates at a char
boundary.

Attachment bodies are never decoded or read on the analyzer path, so peak memory is the raw
message plus the text bodies.

## Limits

| Limit                                     | Value  | Effect                                                        |
| ----------------------------------------- | ------ | ------------------------------------------------------------- |
| `MAX_BODY_TEXT_BYTES`                     | 16 MiB | Truncates `body_text` of the summary and of the content view. |
| `MAX_INLINED_BYTES`                       | 25 MiB | Budget of decoded image bytes inlined into one `body_html`.   |
| `mail-parser` MIME nesting depth          | 64     | Deeper parts stay unparsed.                                   |
| `mail-parser` part count                  | 10 000 | Parts past the limit stay unparsed.                           |
| transfer-encoded `message/rfc822` nesting | 3      | Deeper parts stay as undecoded binary parts.                  |

The crate keeps the `mail-parser` defaults. Content past a limit is degraded, never an error.
The root container counts as one part, so a message holds at most 9 999 attachments. Past that
the last part swallows the rest of the message.

A multipart part with no `boundary` parameter degrades to one listed `multipart/mixed`
attachment with empty body text.

## CID inlining

`ParsedMail::content` rewrites `cid:` references in the HTML body. The sync path never does,
and nothing it produces is stored.

- Classification: a part with a non-empty `Content-ID` and a disposition other than
  `attachment` is an inline part. Every other attachment part is listed.
- Matching: one pass over the HTML finds `cid:` case-insensitively. The reference ends at
  the first whitespace, `"`, `'`, `(`, `)`, `<` or `>`. It is percent-decoded and lowercased,
  then looked up by lowercase `Content-ID`. The whole token must match, so `cid:a` does not
  match inside `cid:ab`. It covers `src=cid:x`, `src="cid:x"` and CSS `url(cid:x)`.
- Duplicate `Content-ID`: the first part in document order wins.
- Output: `data:{type}/{subtype};base64,{payload}`, built from the parsed type tokens,
  lowercased. Only this allow-list is inlined: `image/png`, `image/jpeg`, `image/jpg`,
  `image/pjpeg`, `image/gif`, `image/webp`, `image/bmp`, `image/avif`, `image/x-icon`,
  `image/vnd.microsoft.icon`. SVG and non-image types are not inlined.
- Budget: `MAX_INLINED_BYTES` of decoded bytes per rendered body, counted per occurrence. A
  single image whose decoded size exceeds the remaining budget is not inlined, and the
  budget is not spent on it.
- A reference that is not inlined (unknown id, type outside the allow-list, over budget)
  keeps its original `cid:` text.
- Remote content (`http:` and `https:`) is left untouched.

## Security

- The input is untrusted. It is bounded by the `mail-parser` limits, the body text cap, the
  inline budget and a hostile-input smoke test.
- `body_html` is untrusted and not sanitised. The only rewriting is the `cid:` to `data:`
  step above. The UI must run it through its sanitiser and CSP (MAIL-42, MAIL-45) and never
  render it raw.
- `AttachmentInfo::file_name` is untrusted and stays as the sender wrote it, for display
  only. Every file-system use of a name goes through `safe_file_name`.

## Safe file names

`safe_file_name` turns an untrusted name into one that is safe to save or open on Windows,
Linux, macOS and iOS. The rules are the same on every target. They apply in this order:

1. Keep only the last component after `/` or `\`.
2. Replace `:`, `*`, `?`, `"`, `<`, `>`, `|`, control characters and bidirectional controls
   (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069) with `_`.
3. Strip trailing dots and spaces. A name with nothing left (`""`, `.`, `..`) becomes
   `unnamed`.
4. Prefix `_` to a Windows device name: `CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9` and
   `LPT0` to `LPT9`. The test ignores case and looks at the part before the first dot, so
   `con.txt` is covered.
5. Limit the name to 255 bytes of UTF-8, cutting the stem on a character boundary. The last
   extension is kept when it is at most 32 bytes. Then strip trailing dots and spaces again.

The function is idempotent. It does not resolve name collisions in a target folder: that is
the caller's job (MAIL-78, MAIL-45).
- The parse crate has no `catch_unwind`, so tests see real panics. `MimeAnalyzer::analyze`
  wraps parse and summary in `std::panic::catch_unwind` and falls back to
  `(MessageMetadata::default(), MessageText::default())`. This only works while no Cargo
  profile sets `panic = "abort"`. None does. Do not add one without changing the analyzer.
- Callers of `content()`, `attachments()` and `attachment_bytes()` (MAIL-66, MAIL-39) must
  contain panics themselves, through `std::panic::catch_unwind` or the `JoinError` of
  `tokio::task::spawn_blocking`.

## `MimeAnalyzer`

`mailstore_core::MimeAnalyzer` is a unit struct. It implements `MessageAnalyzer` and
`TextExtractor`.

- `analyze(raw)` parses, builds the summary and splits it. `attachments_text` is always `""`
  until MAIL-39.
- `extract(reader)` reads the whole reader into memory, then returns the text half of
  `analyze`. A read error propagates unchanged, as the `TextExtractor` contract requires.
- The sync tests run on this analyzer, with a counting wrapper that checks it runs once per
  new digest.

## Content view in core

`mailstore_core::content` turns a stored message into a `ContentView`.

- `read_message(access, id)` reads the blob of a message row into memory. An unknown row is
  `MessageNotFound`. It runs under the session mutex.
- `message_content(raw)` runs `ParsedMail::parse(..).content()` through
  `mailstore_core::contained`, outside the mutex, then applies the caps below.
- `contained` runs a closure on `tokio::task::spawn_blocking`. A panic surfaces as
  `CoreError::MessageUnparsable`, so the caller never needs its own `catch_unwind`.
- Caps: `MAX_VIEW_TEXT_BYTES` is 2 MiB and the text is cut on a UTF-8 character boundary
  (`text_truncated`). `MAX_VIEW_HTML_BYTES` is 16 MiB: a larger HTML body becomes `None` with
  `html_omitted`. `MAX_VIEW_ATTACHMENTS` is 1 000 and `attachments_omitted` counts the rest.
- `maintenance::rebuild_search` rebuilds the full-text index with `MimeAnalyzer`. It fails
  with `SyncInProgress` while a sync lease exists.

## Follow-ups

- Inline CID parts that the HTML never references, or that are not inlined, are listed
  nowhere. List them in the content view only, keeping the `has_attachments` rule.
- An HTML body with `<meta charset>` and no MIME charset: honour the meta declaration before
  the windows-1252 fallback.
- Raw 8-bit header bytes (non-encoded Latin-1 subjects): apply the same fallback to headers.
- Empty subject and sender are stored as `""`, not NULL. DTOs (MAIL-65) should treat both
  alike, or the store should map `""` to NULL.
- Coverage-guided fuzzing (`cargo-fuzz`, nightly job on the Linux runner), outside the CI
  gate.
- Store sender display names if the UI needs them. This is a schema change.
