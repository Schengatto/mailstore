use super::{
    CatalogBatch, FolderId, MessageRowId, message_ref, new_catalog, place, record, seed_folder,
    text_with_body,
};
use crate::catalog::{Catalog, FolderMark};

const REBOUND_MARK: FolderMark = FolderMark {
    uid_validity: 2,
    uid_next: 2,
};

fn place_stale_and_rebound(
    batch: &CatalogBatch<'_>,
    folder: FolderId,
) -> (MessageRowId, MessageRowId) {
    let rebound = record(batch, &message_ref(1, 10), &text_with_body("a")).id;
    let unbound = record(batch, &message_ref(2, 10), &text_with_body("b")).id;
    place(batch, rebound, folder, (3, 1));
    place(batch, rebound, folder, (1, 2));
    place(batch, unbound, folder, (5, 1));
    (rebound, unbound)
}

fn validities_of(catalog: &Catalog<'_>, message: MessageRowId) -> Vec<u32> {
    let mut statement = catalog
        .connection()
        .prepare("SELECT uid_validity FROM placements WHERE message_id = ?1 ORDER BY id")
        .unwrap();
    statement
        .query_map([message.get()], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn complete_drops_rebound_stale_placements() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let (rebound, _) = place_stale_and_rebound(&batch, folder);

    batch.complete(folder, REBOUND_MARK).unwrap();

    assert_eq!(validities_of(&catalog, rebound), [2]);
}

#[test]
fn complete_keeps_unbound_stale_placements() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let (_, unbound) = place_stale_and_rebound(&batch, folder);

    batch.complete(folder, REBOUND_MARK).unwrap();

    assert_eq!(validities_of(&catalog, unbound), [1]);
}

#[test]
fn commit_does_not_clean() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let (rebound, _) = place_stale_and_rebound(&batch, folder);

    batch.commit(folder, REBOUND_MARK).unwrap();

    assert_eq!(validities_of(&catalog, rebound), [1, 2]);
}
