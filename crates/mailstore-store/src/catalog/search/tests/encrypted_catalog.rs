use secrecy::SecretBox;

use super::*;
use crate::catalog::migrations::supported_version;

fn catalog_secret() -> SecretBox<[u8; 32]> {
    SecretBox::new(Box::new([5; 32]))
}

fn found(catalog: &Catalog<'_>, query: &str) -> Vec<MessageDigest> {
    digests(&catalog.search().search(query, first_page(10)).unwrap())
}

#[test]
fn indexed_text_is_found_after_reopening_an_encrypted_catalog() {
    let root = tempfile::tempdir().unwrap();
    let secret = catalog_secret();
    let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&secret)).unwrap();
    let digest = seed_message(&catalog, 1, 1);
    catalog
        .search()
        .index(&digest, &text("Quarterly report", ""))
        .unwrap();
    drop(catalog);

    let reopened = Catalog::open(root.path(), CatalogKey::Encrypted(&secret)).unwrap();

    assert_eq!(found(&reopened, "quarterly"), [digest]);
    assert_fts_integrity(&reopened);
}

#[test]
fn encrypted_version_one_catalog_is_upgraded_and_searchable_on_open() {
    let root = tempfile::tempdir().unwrap();
    let secret = catalog_secret();
    let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&secret)).unwrap();
    catalog
        .connection()
        .execute_batch(
            "DROP TABLE message_fts;
             DROP TABLE message_text;
             ALTER TABLE folders DROP COLUMN display_name;
             PRAGMA user_version = 1;",
        )
        .unwrap();
    let digest = seed_message(&catalog, 1, 1);
    set_catalog_headers(&catalog, &digest, "Greeting", "bob@example.org");
    drop(catalog);

    let reopened = Catalog::open(root.path(), CatalogKey::Encrypted(&secret)).unwrap();

    let version: i64 = reopened
        .connection()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, i64::from(supported_version()));
    assert_eq!(found(&reopened, "greeting"), [digest]);
    assert_eq!(found(&reopened, "bob"), [digest]);
    assert_fts_integrity(&reopened);
}
