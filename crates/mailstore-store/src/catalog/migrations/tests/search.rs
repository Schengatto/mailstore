use super::*;

const SQLITE_CONSTRAINT_FOREIGNKEY: i32 = 787;

fn assert_fts_integrity(connection: &Connection) {
    connection
        .execute(
            "INSERT INTO message_fts (message_fts, rank) VALUES ('integrity-check', 1)",
            [],
        )
        .expect("fts integrity check");
}

fn matching_message_ids(connection: &Connection, query: &str) -> Vec<i64> {
    let mut statement = connection
        .prepare("SELECT rowid FROM message_fts WHERE message_fts MATCH ?1 ORDER BY rowid")
        .expect("prepare match");
    statement
        .query_map([query], |row| row.get(0))
        .expect("run match")
        .collect::<Result<_, _>>()
        .expect("read match")
}

#[test]
fn fts5_is_compiled_into_the_bundled_sqlite() {
    let connection = connection();

    let created = connection.execute_batch("CREATE VIRTUAL TABLE probe USING fts5(content)");

    assert!(created.is_ok());
}

#[test]
fn migration_backfills_existing_messages() {
    let mut connection = connection();
    migrate(&mut connection, &MIGRATIONS[..1]).expect("migrate to version 1");
    connection
        .execute_batch(
            "INSERT INTO messages (digest, length, subject, from_address, indexed_at)
                 VALUES (zeroblob(32), 1, 'Quarterly invoice', 'ann@example.com', 0);
             INSERT INTO messages (digest, length, indexed_at)
                 VALUES (randomblob(32), 1, 0);",
        )
        .expect("seed version 1");

    migrate(&mut connection, MIGRATIONS).expect("migrate to latest");

    assert_eq!(
        schema_version(&connection).expect("version"),
        supported_version()
    );
    assert_eq!(row_count(&connection, "message_text"), 2);
    assert_eq!(matching_message_ids(&connection, "invoice"), vec![1]);
    assert_eq!(matching_message_ids(&connection, "example"), vec![1]);
}

#[test]
fn deleting_a_message_removes_its_text_and_index_entry() {
    let connection = migrated_connection();
    connection
        .execute_batch(
            "INSERT INTO messages (digest, length, subject, indexed_at)
                 VALUES (zeroblob(32), 1, 'Quarterly invoice', 0);
             INSERT INTO message_text (message_id, subject) VALUES (1, 'Quarterly invoice');",
        )
        .expect("seed");
    assert_eq!(matching_message_ids(&connection, "invoice"), vec![1]);

    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .expect("delete message");

    assert_eq!(row_count(&connection, "message_text"), 0);
    assert!(matching_message_ids(&connection, "invoice").is_empty());
    assert_fts_integrity(&connection);
}

#[test]
fn updating_message_text_replaces_its_index_entry_in_every_column() {
    let connection = migrated_connection();
    connection
        .execute_batch(
            "INSERT INTO messages (digest, length, indexed_at) VALUES (zeroblob(32), 1, 0);
             INSERT INTO message_text (message_id, subject, from_address, body_text, attachments_text)
                 VALUES (1, 'oldsubject', 'oldsender', 'oldbody', 'oldattachment');",
        )
        .expect("seed");
    for term in ["oldsubject", "oldsender", "oldbody", "oldattachment"] {
        assert_eq!(matching_message_ids(&connection, term), vec![1], "{term}");
    }

    connection
        .execute(
            "UPDATE message_text
                 SET subject = 'newsubject', from_address = 'newsender',
                     body_text = 'newbody', attachments_text = 'newattachment'
                 WHERE message_id = 1",
            [],
        )
        .expect("update");

    for term in ["oldsubject", "oldsender", "oldbody", "oldattachment"] {
        assert!(matching_message_ids(&connection, term).is_empty(), "{term}");
    }
    for term in ["newsubject", "newsender", "newbody", "newattachment"] {
        assert_eq!(matching_message_ids(&connection, term), vec![1], "{term}");
    }
    assert_fts_integrity(&connection);
}

#[test]
fn message_text_requires_an_existing_message() {
    let connection = migrated_connection();

    let inserted = connection.execute(
        "INSERT INTO message_text (message_id, subject) VALUES (42, 'orphan')",
        [],
    );

    match inserted {
        Err(rusqlite::Error::SqliteFailure(failure, _)) => {
            assert_eq!(failure.code, rusqlite::ErrorCode::ConstraintViolation);
            assert_eq!(failure.extended_code, SQLITE_CONSTRAINT_FOREIGNKEY);
        }
        other => panic!("expected a foreign key violation, got {other:?}"),
    }
}
