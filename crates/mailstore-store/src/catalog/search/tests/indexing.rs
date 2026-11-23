use super::*;

#[test]
fn indexed_text_is_found_and_returns_digest_and_length() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 4096);
    catalog
        .search()
        .index(&digest, &text("Quarterly report", ""))
        .unwrap();

    let results = catalog
        .search()
        .search("quarterly", first_page(10))
        .unwrap();

    assert_eq!(results.messages.len(), 1);
    assert_eq!(results.messages[0].digest, digest);
    assert_eq!(results.messages[0].length, 4096);
    assert!(!results.has_more);
}

#[test]
fn index_twice_replaces_the_previous_text() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let search = catalog.search();
    search.index(&digest, &text("alpha", "")).unwrap();

    search.index(&digest, &text("omega", "")).unwrap();

    assert!(
        search
            .search("alpha", first_page(10))
            .unwrap()
            .messages
            .is_empty()
    );
    assert_eq!(
        digests(&search.search("omega", first_page(10)).unwrap()),
        [digest]
    );
    assert_fts_integrity(&catalog);
}

#[test]
fn index_with_empty_subject_and_sender_keeps_the_catalog_values() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    set_catalog_headers(&catalog, &digest, "Greeting", "bob@example.org");
    let search = catalog.search();

    search.index(&digest, &text("", "plain body")).unwrap();

    assert_eq!(
        digests(&search.search("greeting", first_page(10)).unwrap()),
        [digest]
    );
    assert_eq!(
        digests(&search.search("bob", first_page(10)).unwrap()),
        [digest]
    );
    assert_fts_integrity(&catalog);
}

#[test]
fn index_with_a_subject_replaces_the_catalog_subject() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    set_catalog_headers(&catalog, &digest, "Greeting", "bob@example.org");
    let search = catalog.search();

    search.index(&digest, &text("Farewell", "")).unwrap();

    assert!(
        search
            .search("greeting", first_page(10))
            .unwrap()
            .messages
            .is_empty()
    );
    assert_eq!(
        digests(&search.search("farewell", first_page(10)).unwrap()),
        [digest]
    );
    assert_fts_integrity(&catalog);
}

#[test]
fn index_reports_whether_the_message_exists() {
    let (_root, catalog) = new_catalog();
    let known = seed_message(&catalog, 1, 1);
    let unknown = MessageDigest::from_bytes([9; 32]);
    let search = catalog.search();

    assert!(search.index(&known, &text("a", "")).unwrap());
    assert!(!search.index(&unknown, &text("a", "")).unwrap());
}

#[test]
fn remove_deletes_the_text_once() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let search = catalog.search();
    search.index(&digest, &text("invoice", "")).unwrap();

    assert!(search.remove(&digest).unwrap());
    assert!(
        search
            .search("invoice", first_page(10))
            .unwrap()
            .messages
            .is_empty()
    );
    assert!(!search.remove(&digest).unwrap());
    assert_fts_integrity(&catalog);
}

#[test]
fn every_text_column_is_searchable() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let full_text = MessageText {
        subject: "subjectword".to_owned(),
        from_address: "sender@example.org".to_owned(),
        body_text: "bodyword".to_owned(),
        attachments_text: "attachmentword".to_owned(),
    };
    let search = catalog.search();
    search.index(&digest, &full_text).unwrap();

    for query in ["subjectword", "sender", "bodyword", "attachmentword"] {
        let results = search.search(query, first_page(10)).unwrap();
        assert_eq!(digests(&results), [digest], "query {query}");
    }
}

#[test]
fn accents_fold_in_both_directions() {
    let (_root, catalog) = new_catalog();
    let accented = seed_message(&catalog, 1, 1);
    let plain = seed_message(&catalog, 2, 1);
    let search = catalog.search();
    search.index(&accented, &text("café", "")).unwrap();
    search.index(&plain, &text("rendezvous", "")).unwrap();

    assert_eq!(
        digests(&search.search("cafe", first_page(10)).unwrap()),
        [accented]
    );
    search.index(&plain, &text("cafe", "")).unwrap();
    let found = digests(&search.search("café", first_page(10)).unwrap());
    assert_eq!(found, [plain, accented]);
}

#[test]
fn last_word_matches_as_a_prefix() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let search = catalog.search();
    search.index(&digest, &text("Invoice 2024", "")).unwrap();

    assert_eq!(
        digests(&search.search("invo", first_page(10)).unwrap()),
        [digest]
    );
}

#[test]
fn queries_without_searchable_words_return_nothing() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let search = catalog.search();
    search.index(&digest, &text("invoice", "")).unwrap();

    for query in ["", "   ", "!!! ???", "*", "\"\"", "()"] {
        assert_eq!(
            search.search(query, first_page(10)).unwrap(),
            SearchResults::default(),
            "query {query:?}"
        );
    }
}

#[test]
fn deleting_the_message_removes_its_text_from_the_index() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    let search = catalog.search();
    search.index(&digest, &text("invoice", "")).unwrap();

    catalog
        .connection()
        .execute("DELETE FROM messages", [])
        .unwrap();

    assert!(
        search
            .search("invoice", first_page(10))
            .unwrap()
            .messages
            .is_empty()
    );
    assert_fts_integrity(&catalog);
}
