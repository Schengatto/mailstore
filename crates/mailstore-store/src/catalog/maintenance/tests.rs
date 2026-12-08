use secrecy::SecretBox;

use super::CatalogCounts;
use crate::catalog::writes::tests::{
    message_ref, new_catalog, place, record, seed_folder, text_with_body,
};
use crate::catalog::{CATALOG_FILE, Catalog, CatalogKey, FolderMark};

fn secret(seed: u8) -> SecretBox<[u8; 32]> {
    SecretBox::new(Box::new([seed; 32]))
}

#[test]
fn counts_follow_a_batch_insert() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(1, 10), &text_with_body("alpha"));
    place(&batch, recorded.id, folder, (1, 7));
    batch
        .commit(
            folder,
            FolderMark {
                uid_validity: 7,
                uid_next: 2,
            },
        )
        .unwrap();

    assert_eq!(
        catalog.counts().unwrap(),
        CatalogCounts {
            accounts: 1,
            folders: 1,
            messages: 1,
            placements: 1,
        }
    );
}

#[test]
fn fresh_plaintext_catalog_has_no_integrity_problems() {
    let (_root, catalog) = new_catalog();
    assert_eq!(catalog.check_integrity(false).unwrap().problems, 0);
}

#[test]
fn fresh_encrypted_catalog_has_no_integrity_problems() {
    let root = tempfile::tempdir().unwrap();
    let key = secret(5);
    let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
    assert_eq!(catalog.check_integrity(true).unwrap().problems, 0);
}

#[test]
fn vacuum_leaves_no_side_files_and_the_catalog_reopens() {
    let root = tempfile::tempdir().unwrap();
    let key = secret(6);
    let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
    catalog.put_setting("theme", "dark").unwrap();

    catalog.vacuum().unwrap();
    drop(catalog);

    let names: Vec<String> = std::fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [CATALOG_FILE]);
    let reopened = Catalog::open(root.path(), CatalogKey::Encrypted(&key)).unwrap();
    assert_eq!(
        reopened.get_setting("theme").unwrap().as_deref(),
        Some("dark")
    );
}
