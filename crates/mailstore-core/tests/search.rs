#[cfg(test)]
mod support;

use mailstore_core::search::{self, MAX_QUERY_BYTES, MAX_SEARCH_OFFSET, SearchCursor};
use mailstore_core::{CoreError, InputField, PageRequest};
use support::catalog_seed::{fixture, seed_folder_messages};

fn page_at(offset: Option<u32>, limit: Option<u32>) -> PageRequest<SearchCursor> {
    PageRequest {
        after: offset.map(|offset| SearchCursor { offset }),
        limit,
    }
}

#[test]
fn search_returns_summaries_in_rank_order_with_an_offset_cursor() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 5, "report");

    let first = search::query(&access, "report", page_at(None, Some(2))).unwrap();
    let second = search::query(
        &access,
        "report",
        page_at(first.next.map(|c| c.offset), Some(2)),
    )
    .unwrap();
    let third = search::query(
        &access,
        "report",
        page_at(second.next.map(|c| c.offset), Some(2)),
    )
    .unwrap();

    assert_eq!(first.next, Some(SearchCursor { offset: 2 }));
    assert_eq!(second.next, Some(SearchCursor { offset: 4 }));
    assert_eq!(third.next, None);
    let ids: Vec<i64> = [&first, &second, &third]
        .iter()
        .flat_map(|page| page.items.iter().map(|item| item.id.get()))
        .collect();
    assert_eq!(ids.len(), 5);
    assert!(ids.windows(2).all(|pair| pair[0] > pair[1]));
    assert!(
        first.items[0]
            .subject
            .as_deref()
            .unwrap()
            .starts_with("report")
    );
}

#[test]
fn search_rejects_offset_10001_and_query_of_1025_bytes() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 2, "report");

    let past_cap = search::query(
        &access,
        "report",
        page_at(Some(MAX_SEARCH_OFFSET + 1), None),
    );
    let too_long = search::query(
        &access,
        &"a".repeat(MAX_QUERY_BYTES + 1),
        page_at(None, None),
    );

    assert!(matches!(
        past_cap,
        Err(CoreError::InvalidInput(InputField::Cursor))
    ));
    assert!(matches!(
        too_long,
        Err(CoreError::InvalidInput(InputField::Query))
    ));
}

#[test]
fn search_accepts_offset_10000_and_query_of_1024_bytes() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 2, "report");

    let at_cap = search::query(&access, "report", page_at(Some(MAX_SEARCH_OFFSET), None)).unwrap();
    let longest =
        search::query(&access, &"a".repeat(MAX_QUERY_BYTES), page_at(None, None)).unwrap();

    assert!(at_cap.items.is_empty());
    assert_eq!(at_cap.next, None);
    assert!(longest.items.is_empty());
}

#[test]
fn operator_only_query_returns_an_empty_page() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 2, "report");

    for text in ["\"", "AND", "NOT", ""] {
        let page = search::query(&access, text, page_at(None, None)).unwrap();
        assert!(page.items.is_empty(), "query {text:?}");
        assert_eq!(page.next, None);
    }
}

#[test]
fn search_rejects_page_limits_zero_and_201() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 2, "report");

    for limit in [0, 201] {
        let outcome = search::query(&access, "report", page_at(None, Some(limit)));
        assert!(matches!(
            outcome,
            Err(CoreError::InvalidInput(InputField::PageLimit))
        ));
    }
}
