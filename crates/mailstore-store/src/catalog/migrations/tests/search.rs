use super::*;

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

    assert_eq!(schema_version(&connection).expect("version"), 2);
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
}

#[test]
fn updating_message_text_replaces_its_index_entry() {
    let connection = migrated_connection();
    connection
        .execute_batch(
            "INSERT INTO messages (digest, length, indexed_at) VALUES (zeroblob(32), 1, 0);
             INSERT INTO message_text (message_id, subject) VALUES (1, 'old subject');
             UPDATE message_text SET subject = 'fresh subject', body_text = 'zebra' WHERE message_id = 1;",
        )
        .expect("seed and update");

    assert!(matching_message_ids(&connection, "old").is_empty());
    assert_eq!(matching_message_ids(&connection, "fresh"), vec![1]);
    assert_eq!(matching_message_ids(&connection, "zebra"), vec![1]);
}

#[test]
fn message_text_requires_an_existing_message() {
    let connection = migrated_connection();

    let inserted = connection.execute(
        "INSERT INTO message_text (message_id, subject) VALUES (42, 'orphan')",
        [],
    );

    assert!(inserted.is_err());
}
