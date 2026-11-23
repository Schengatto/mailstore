use super::*;

fn seed_indexed(
    catalog: &Catalog<'_>,
    count: u32,
    indexed_text: &MessageText,
) -> Vec<MessageDigest> {
    (1..=count)
        .map(|number| {
            let digest = seed_message(catalog, number, number);
            catalog.search().index(&digest, indexed_text).unwrap();
            digest
        })
        .collect()
}

const LONGER_HIT: &str = "invoice alpha";

fn assert_weighted_hit_ranks_first(winner: &MessageText, losers: &MessageText) {
    let (_root, catalog) = new_catalog();
    let search = catalog.search();
    let winner_digest = seed_message(&catalog, 1, 1);
    search.index(&winner_digest, winner).unwrap();
    for number in 2..=4 {
        let loser_digest = seed_message(&catalog, number, 1);
        search.index(&loser_digest, losers).unwrap();
    }

    let found = digests(&search.search("invoice", first_page(10)).unwrap());

    assert_eq!(found.len(), 4);
    assert_eq!(found[0], winner_digest);
}

#[test]
fn subject_hit_ranks_before_body_only_hit() {
    assert_weighted_hit_ranks_first(&text(LONGER_HIT, ""), &text("", "invoice"));
}

#[test]
fn sender_hit_ranks_before_body_only_hit() {
    let sender_hit = MessageText {
        from_address: LONGER_HIT.to_owned(),
        ..MessageText::default()
    };

    assert_weighted_hit_ranks_first(&sender_hit, &text("", "invoice"));
}

#[test]
fn body_hit_ranks_before_attachment_only_hit() {
    let attachment_only = MessageText {
        attachments_text: "invoice".to_owned(),
        ..MessageText::default()
    };

    assert_weighted_hit_ranks_first(&text("", LONGER_HIT), &attachment_only);
}

#[test]
fn equal_scores_order_by_newest_row_first() {
    let (_root, catalog) = new_catalog();
    let seeded = seed_indexed(&catalog, 3, &text("report", ""));

    let found = digests(&catalog.search().search("report", first_page(10)).unwrap());

    assert_eq!(found, [seeded[2], seeded[1], seeded[0]]);
}

#[test]
fn pages_walk_the_results_and_has_more_is_exact() {
    let (_root, catalog) = new_catalog();
    let seeded = seed_indexed(&catalog, 5, &text("report", ""));
    let newest_first: Vec<_> = seeded.iter().rev().copied().collect();
    let expectations = [
        (0, 0..2, true),
        (2, 2..4, true),
        (4, 4..5, false),
        (5, 5..5, false),
    ];

    for (offset, expected_range, expected_has_more) in expectations {
        let results = catalog
            .search()
            .search("report", SearchPage { offset, limit: 2 })
            .unwrap();

        assert_eq!(
            digests(&results),
            newest_first[expected_range],
            "offset {offset}"
        );
        assert_eq!(results.has_more, expected_has_more, "offset {offset}");
    }
}

#[test]
fn has_more_is_false_when_the_page_ends_exactly_at_the_last_row() {
    let (_root, catalog) = new_catalog();
    seed_indexed(&catalog, 4, &text("report", ""));

    let results = catalog
        .search()
        .search(
            "report",
            SearchPage {
                offset: 2,
                limit: 2,
            },
        )
        .unwrap();

    assert_eq!(results.messages.len(), 2);
    assert!(!results.has_more);
}

#[test]
fn limit_above_the_maximum_is_capped() {
    let (_root, catalog) = new_catalog();
    seed_indexed(&catalog, 205, &text("report", ""));

    let results = catalog
        .search()
        .search("report", first_page(u32::MAX))
        .unwrap();

    assert_eq!(results.messages.len(), 200);
    assert!(results.has_more);
}

#[test]
fn zero_limit_returns_nothing() {
    let (_root, catalog) = new_catalog();
    seed_indexed(&catalog, 2, &text("report", ""));

    let results = catalog.search().search("report", first_page(0)).unwrap();

    assert_eq!(results, SearchResults::default());
}

#[test]
fn huge_offset_returns_nothing_without_error() {
    let (_root, catalog) = new_catalog();
    seed_indexed(&catalog, 2, &text("report", ""));

    let results = catalog
        .search()
        .search(
            "report",
            SearchPage {
                offset: u32::MAX,
                limit: u32::MAX,
            },
        )
        .unwrap();

    assert_eq!(results, SearchResults::default());
}
