use rusqlite::{Connection, TransactionBehavior};

use crate::error::StoreError;

pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001.sql"),
    include_str!("migrations/0002.sql"),
    include_str!("migrations/0003.sql"),
];

pub(crate) fn catalog_error(error: rusqlite::Error) -> StoreError {
    StoreError::Catalog(Box::new(error))
}

fn version_count(migrations: &[&str]) -> u32 {
    u32::try_from(migrations.len()).unwrap_or(u32::MAX)
}

pub(crate) fn supported_version() -> u32 {
    version_count(MIGRATIONS)
}

pub(crate) fn schema_version(connection: &Connection) -> Result<u32, StoreError> {
    connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(catalog_error)
}

pub(crate) fn migrate(connection: &mut Connection, migrations: &[&str]) -> Result<(), StoreError> {
    let current = schema_version(connection)?;
    let supported = version_count(migrations);
    if current > supported {
        return Err(StoreError::CatalogTooNew {
            found: current,
            supported,
        });
    }
    let pending = migrations.iter().zip(1..).skip(current as usize);
    for (sql, version) in pending {
        apply(connection, sql, version)?;
    }
    Ok(())
}

fn apply(connection: &mut Connection, sql: &str, version: u32) -> Result<(), StoreError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(catalog_error)?;
    transaction.execute_batch(sql).map_err(catalog_error)?;
    transaction
        .pragma_update(None, "user_version", version)
        .map_err(catalog_error)?;
    transaction.commit().map_err(catalog_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    mod search;

    type SchemaRow = (String, String, Option<String>);

    fn connection() -> Connection {
        let connection = Connection::open_in_memory().expect("open in memory");
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        connection
    }

    fn migrated_connection() -> Connection {
        let mut connection = connection();
        migrate(&mut connection, MIGRATIONS).expect("migrate");
        connection
    }

    fn schema_dump(connection: &Connection) -> Vec<SchemaRow> {
        let mut statement = connection
            .prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY name")
            .expect("prepare dump");
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("run dump")
            .collect::<Result<_, _>>()
            .expect("read dump")
    }

    fn row_count(connection: &Connection, table: &str) -> i64 {
        connection
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("count rows")
    }

    #[test]
    fn bundled_sqlite_meets_the_floor() {
        assert!(rusqlite::version_number() >= 3_038_000);
    }

    #[test]
    fn migrates_from_empty_to_latest() {
        let connection = migrated_connection();

        assert_eq!(
            schema_version(&connection).expect("version") as usize,
            MIGRATIONS.len()
        );
    }

    #[test]
    fn migrates_from_each_prior_version() {
        let fresh = schema_dump(&migrated_connection());

        for prior in 0..MIGRATIONS.len() {
            let mut connection = connection();
            migrate(&mut connection, &MIGRATIONS[..prior]).expect("migrate to prior");
            assert_eq!(
                schema_version(&connection).expect("version") as usize,
                prior
            );

            migrate(&mut connection, MIGRATIONS).expect("migrate to latest");

            assert_eq!(schema_dump(&connection), fresh);
        }
    }

    #[test]
    fn migrating_twice_changes_nothing() {
        let mut connection = migrated_connection();
        let before = schema_dump(&connection);

        migrate(&mut connection, MIGRATIONS).expect("migrate again");

        assert_eq!(schema_dump(&connection), before);
    }

    #[test]
    fn newer_schema_is_refused() {
        let mut connection = connection();
        connection
            .pragma_update(None, "user_version", 99)
            .expect("set version");

        let error = migrate(&mut connection, MIGRATIONS).expect_err("too new");

        assert!(matches!(
            error,
            StoreError::CatalogTooNew { found: 99, supported } if supported as usize == MIGRATIONS.len()
        ));
        assert!(schema_dump(&connection).is_empty());
        assert_eq!(schema_version(&connection).expect("version"), 99);
    }

    #[test]
    fn migrate_gates_on_the_migrations_it_is_given() {
        let mut connection = connection();
        connection
            .pragma_update(None, "user_version", 1)
            .expect("set version");

        let error = migrate(&mut connection, &[]).expect_err("too new for an empty list");

        assert!(matches!(
            error,
            StoreError::CatalogTooNew {
                found: 1,
                supported: 0
            }
        ));
    }

    #[test]
    fn failing_migration_rolls_back() {
        let mut connection = connection();
        let failing = [
            MIGRATIONS[0],
            "CREATE TABLE half (x INTEGER); SELECT * FROM missing_table;",
        ];

        let result = migrate(&mut connection, &failing);

        assert!(matches!(result, Err(StoreError::Catalog(_))));
        assert_eq!(schema_version(&connection).expect("version"), 1);
        let half_tables: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'half'",
                [],
                |row| row.get(0),
            )
            .expect("count half");
        assert_eq!(half_tables, 0);
    }

    #[test]
    fn digest_must_be_32_bytes() {
        let connection = migrated_connection();
        let short_digest = vec![0_u8; 31];

        let tombstone = connection.execute(
            "INSERT INTO tombstones (digest, deleted_at) VALUES (?1, 0)",
            [&short_digest],
        );
        let message = connection.execute(
            "INSERT INTO messages (digest, length, indexed_at) VALUES (?1, 0, 0)",
            [&short_digest],
        );

        assert!(tombstone.is_err());
        assert!(message.is_err());
    }

    #[test]
    fn deleting_an_account_cascades() {
        let connection = migrated_connection();
        connection
            .execute_batch(
                "INSERT INTO accounts (provider_id, display_name, kind, host, port, username)
                     VALUES ('p', 'n', 'imap', 'h', 993, 'u');
                 INSERT INTO folders (account_id, path) VALUES (1, 'INBOX');
                 INSERT INTO messages (digest, length, indexed_at)
                     VALUES (zeroblob(32), 10, 0);
                 INSERT INTO placements (message_id, folder_id, uid, uid_validity, fetched_at)
                     VALUES (1, 1, 1, 1, 0);
                 INSERT INTO credentials (account_id, password) VALUES (1, 'secret');
                 INSERT INTO oauth_tokens (account_id, access_token) VALUES (1, 'token');
                 DELETE FROM accounts WHERE id = 1;",
            )
            .expect("seed and delete");

        for emptied in ["folders", "placements", "credentials", "oauth_tokens"] {
            assert_eq!(row_count(&connection, emptied), 0, "{emptied}");
        }
        assert_eq!(row_count(&connection, "messages"), 1);
    }
}
