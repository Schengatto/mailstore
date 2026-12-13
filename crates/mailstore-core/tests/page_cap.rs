#[cfg(test)]
mod support;

use std::collections::HashSet;

use mailstore_core::messages;
use mailstore_core::search::{self, SearchCursor};
use mailstore_core::{MessageCursor, MessageRowId, PageRequest};
use support::catalog_seed::{fixture, seed_folder_messages};

const SEEDED: u32 = 10_000;
const CAPPED_LIMIT: u32 = 200;

fn assert_every_id_seen_once(ids: &[MessageRowId]) {
    let unique: HashSet<i64> = ids.iter().map(|id| id.get()).collect();
    assert_eq!(ids.len(), SEEDED as usize);
    assert_eq!(unique.len(), SEEDED as usize);
}

#[test]
fn message_list_walks_10000_placements_in_capped_pages() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let (_account, folder) = seed_folder_messages(&access, SEEDED, "invoice");
    let mut ids = Vec::new();
    let mut after: Option<MessageCursor> = None;

    loop {
        let request = PageRequest {
            after,
            limit: Some(CAPPED_LIMIT),
        };
        let page = messages::list(&access, folder, request).unwrap();
        assert!(page.items.len() <= CAPPED_LIMIT as usize);
        ids.extend(page.items.iter().map(|item| item.id));
        after = page.next;
        if after.is_none() {
            break;
        }
    }

    assert_every_id_seen_once(&ids);
}

#[test]
fn search_walks_10000_matches_in_capped_pages() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, SEEDED, "invoice");
    let mut ids = Vec::new();
    let mut after: Option<SearchCursor> = None;

    loop {
        let request = PageRequest {
            after,
            limit: Some(CAPPED_LIMIT),
        };
        let page = search::query(&access, "invoice", request).unwrap();
        assert!(page.items.len() <= CAPPED_LIMIT as usize);
        ids.extend(page.items.iter().map(|item| item.id));
        after = page.next;
        if after.is_none() {
            break;
        }
    }

    assert_every_id_seen_once(&ids);
}

#[test]
fn next_cursor_is_withheld_past_the_offset_cap() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, SEEDED + 2, "invoice");
    let request = PageRequest {
        after: Some(SearchCursor { offset: 9_999 }),
        limit: Some(2),
    };

    let page = search::query(&access, "invoice", request).unwrap();

    assert_eq!(page.items.len(), 2);
    assert_eq!(page.next, None);
}
