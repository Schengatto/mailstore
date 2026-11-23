CREATE TABLE message_text (
    message_id INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
    subject TEXT NOT NULL DEFAULT '',
    from_address TEXT NOT NULL DEFAULT '',
    body_text TEXT NOT NULL DEFAULT '',
    attachments_text TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE VIRTUAL TABLE message_fts USING fts5(
    subject,
    from_address,
    body_text,
    attachments_text,
    content = 'message_text',
    content_rowid = 'message_id',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TRIGGER message_text_after_insert AFTER INSERT ON message_text BEGIN
    INSERT INTO message_fts (rowid, subject, from_address, body_text, attachments_text)
    VALUES (new.message_id, new.subject, new.from_address, new.body_text, new.attachments_text);
END;

CREATE TRIGGER message_text_after_delete AFTER DELETE ON message_text BEGIN
    INSERT INTO message_fts (message_fts, rowid, subject, from_address, body_text, attachments_text)
    VALUES ('delete', old.message_id, old.subject, old.from_address, old.body_text, old.attachments_text);
END;

CREATE TRIGGER message_text_after_update AFTER UPDATE ON message_text BEGIN
    INSERT INTO message_fts (message_fts, rowid, subject, from_address, body_text, attachments_text)
    VALUES ('delete', old.message_id, old.subject, old.from_address, old.body_text, old.attachments_text);
    INSERT INTO message_fts (rowid, subject, from_address, body_text, attachments_text)
    VALUES (new.message_id, new.subject, new.from_address, new.body_text, new.attachments_text);
END;

INSERT INTO message_text (message_id, subject, from_address)
SELECT id, coalesce(subject, ''), coalesce(from_address, '') FROM messages;
