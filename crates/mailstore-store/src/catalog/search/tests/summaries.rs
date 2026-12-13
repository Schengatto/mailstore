use super::*;
use crate::catalog::MessageRowId;

fn row_ids(page: &crate::catalog::SummaryPage) -> Vec<MessageRowId> {
    page.messages.iter().map(|summary| summary.id).collect()
}

#[test]
fn search_summaries_keep_rank_order_and_report_more() {
    let (_root, catalog) = new_catalog();
    for number in 1..=3 {
        let digest = seed_message(&catalog, number, number);
        catalog
            .search()
            .index(&digest, &text("report", ""))
            .unwrap();
    }

    let first = catalog.search_summaries("report", first_page(2)).unwrap();
    let second = catalog
        .search_summaries(
            "report",
            SearchPage {
                offset: 2,
                limit: 2,
            },
        )
        .unwrap();

    assert_eq!(
        row_ids(&first),
        [MessageRowId::new(3), MessageRowId::new(2)]
    );
    assert!(first.has_more);
    assert_eq!(first.messages[0].length, 3);
    assert_eq!(row_ids(&second), [MessageRowId::new(1)]);
    assert!(!second.has_more);
}

#[test]
fn operator_only_query_gives_an_empty_summary_page() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    catalog
        .search()
        .index(&digest, &text("report", ""))
        .unwrap();

    for query in ["\"", "AND"] {
        let page = catalog.search_summaries(query, first_page(10)).unwrap();

        assert!(page.messages.is_empty());
        assert!(!page.has_more);
    }
}
