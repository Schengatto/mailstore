CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider_id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    use_tls INTEGER NOT NULL DEFAULT 1,
    username TEXT NOT NULL,
    last_sync_at INTEGER
) STRICT;

CREATE TABLE folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    delimiter TEXT NOT NULL DEFAULT '',
    uid_validity INTEGER NOT NULL DEFAULT 0,
    uid_next INTEGER NOT NULL DEFAULT 1,
    UNIQUE(account_id, path)
) STRICT;

CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    digest BLOB NOT NULL UNIQUE CHECK (length(digest) = 32),
    length INTEGER NOT NULL CHECK (length >= 0),
    message_id TEXT,
    subject TEXT,
    from_address TEXT,
    to_addresses TEXT NOT NULL DEFAULT '[]',
    cc_addresses TEXT NOT NULL DEFAULT '[]',
    sent_at INTEGER,
    has_attachments INTEGER NOT NULL DEFAULT 0,
    indexed_at INTEGER NOT NULL
) STRICT;

CREATE TABLE placements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    uid INTEGER NOT NULL,
    uid_validity INTEGER NOT NULL,
    flags TEXT NOT NULL DEFAULT '[]',
    fetched_at INTEGER NOT NULL,
    UNIQUE(message_id, folder_id, uid)
) STRICT;

CREATE TABLE tombstones (
    digest BLOB PRIMARY KEY CHECK (length(digest) = 32),
    deleted_at INTEGER NOT NULL
) WITHOUT ROWID, STRICT;

CREATE TABLE credentials (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    password TEXT NOT NULL
) STRICT;

CREATE TABLE oauth_tokens (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    access_token TEXT NOT NULL,
    refresh_token TEXT,
    expires_at INTEGER,
    scope TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX placements_by_folder ON placements(folder_id, message_id);

CREATE INDEX messages_by_sent_at ON messages(sent_at, id);
