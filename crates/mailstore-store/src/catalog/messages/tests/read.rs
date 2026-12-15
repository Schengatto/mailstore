use super::{Seed, add_message, folder_with_account, ids, single_folder_catalog};
use crate::catalog::writes::tests::new_catalog;
use crate::catalog::{Catalog, FolderId, MessageCursor, MessageRowId};

const NO_CURSOR: Option<MessageCursor> = None;

#[test]
fn folder_messages_are_newest_first_with_undated_last() {
    let (_root, catalog, folder) = single_folder_catalog();
    let oldest = add_message(&catalog, &[(folder, 1)], &Seed::dated(1, Some(10)));
    let newest = add_message(&catalog, &[(folder, 2)], &Seed::dated(2, Some(30)));
    let undated = add_message(&catalog, &[(folder, 3)], &Seed::dated(3, None));
    let middle = add_message(&catalog, &[(folder, 4)], &Seed::dated(4, Some(20)));

    let page = catalog.messages_in_folder(folder, NO_CURSOR, 10).unwrap();

    assert_eq!(ids(&page), [newest, middle, oldest, undated]);
    assert!(!page.has_more);
    let first = &page.messages[0];
    assert_eq!(first.sent_at, Some(30));
    assert_eq!(first.length, 12);
    assert!(first.has_attachments);
    assert_eq!(first.subject.as_deref(), Some("Subject"));
    assert_eq!(first.from_address.as_deref(), Some("sender@example.test"));
}

fn seed_mixed_dates(catalog: &Catalog<'_>, folder: FolderId) {
    let dates = [
        Some(100),
        Some(100),
        Some(100),
        Some(50),
        Some(50),
        None,
        None,
        None,
        Some(200),
    ];
    for (index, sent_at) in dates.into_iter().enumerate() {
        let number = u8::try_from(index).unwrap() + 1;
        let uid = u32::from(number);
        add_message(catalog, &[(folder, uid)], &Seed::dated(number, sent_at));
    }
}

#[test]
fn keyset_pages_cross_equal_and_null_dates_without_gaps_or_duplicates() {
    let (_root, catalog, folder) = single_folder_catalog();
    seed_mixed_dates(&catalog, folder);
    let full = ids(&catalog.messages_in_folder(folder, NO_CURSOR, 200).unwrap());
    assert_eq!(full.len(), 9);

    let mut walked = Vec::new();
    let mut cursor = NO_CURSOR;
    loop {
        let page = catalog.messages_in_folder(folder, cursor, 2).unwrap();
        walked.extend(ids(&page));
        let Some(last) = page.messages.last() else {
            break;
        };
        cursor = Some(MessageCursor {
            sent_at: last.sent_at,
            id: last.id,
        });
        if !page.has_more {
            break;
        }
    }

    let expected: Vec<MessageRowId> = [9, 3, 2, 1, 5, 4, 8, 7, 6]
        .into_iter()
        .map(MessageRowId::new)
        .collect();
    assert_eq!(full, expected);
    assert_eq!(walked, expected);
}

#[test]
fn limit_is_clamped_to_at_least_one_row() {
    let (_root, catalog, folder) = single_folder_catalog();
    add_message(&catalog, &[(folder, 1)], &Seed::dated(1, Some(1)));
    add_message(&catalog, &[(folder, 2)], &Seed::dated(2, Some(2)));

    let page = catalog.messages_in_folder(folder, NO_CURSOR, 0).unwrap();

    assert_eq!(page.messages.len(), 1);
    assert!(page.has_more);
}

#[test]
fn duplicate_placements_list_a_message_once() {
    let (_root, catalog, folder) = single_folder_catalog();
    let message = add_message(
        &catalog,
        &[(folder, 1), (folder, 2)],
        &Seed::dated(1, Some(5)),
    );

    let page = catalog.messages_in_folder(folder, NO_CURSOR, 10).unwrap();

    assert_eq!(ids(&page), [message]);
}

#[test]
fn message_detail_carries_addresses_and_every_folder() {
    let (_root, catalog) = new_catalog();
    let folders = folder_with_account(&catalog, &["INBOX", "Archive"]);
    let seed = Seed {
        number: 1,
        sent_at: Some(42),
        to: &["a@example.test", "b@example.test"],
        cc: &["c@example.test"],
    };
    let id = add_message(&catalog, &[(folders[0], 1), (folders[1], 1)], &seed);

    let detail = catalog.message(id).unwrap().unwrap();

    assert_eq!(detail.summary.id, id);
    assert_eq!(detail.summary.sent_at, Some(42));
    assert_eq!(detail.message_id.as_deref(), Some("<1@example.test>"));
    assert_eq!(detail.to_addresses, ["a@example.test", "b@example.test"]);
    assert_eq!(detail.cc_addresses, ["c@example.test"]);
    assert_eq!(detail.indexed_at, 7);
    assert_eq!(detail.folders, folders);
}

#[test]
fn missing_message_detail_reads_as_none() {
    let (_root, catalog) = new_catalog();

    assert_eq!(catalog.message(MessageRowId::new(404)).unwrap(), None);
    assert_eq!(
        catalog
            .messages_in_folder(FolderId::new(404), NO_CURSOR, 10)
            .unwrap()
            .messages,
        []
    );
}
