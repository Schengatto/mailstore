use super::*;

const FRAGMENTS: &[&str] = &[
    "AND",
    "OR",
    "NOT",
    "NEAR(",
    "NEAR(a b)",
    "col:x",
    "subject:foo",
    "\"",
    "\"\"",
    "(",
    ")",
    "^",
    "+",
    "-",
    "*",
    "ⓐ",
    "\u{301}",
    "\u{93e}",
    "😀",
    "\u{0}",
    "\t",
    "café",
    "a",
    "{",
    "}",
    ":",
    "'",
    ";",
    "%",
    "_",
    "\\",
    "NEAR",
    "invoice",
];

const SEPARATORS: &[&str] = &["", " ", "  ", "\t", "\n"];

fn hostile_inputs() -> Vec<String> {
    let mut inputs: Vec<String> = [
        "AND",
        "OR",
        "NOT",
        "NEAR(",
        "NEAR(a b)",
        "col:x",
        "subject:foo",
        "\"",
        "\"\"",
        "\"unbalanced",
        "(",
        ")",
        "^",
        "+",
        "-",
        "*",
        "ⓐ",
        "foo ⓐ",
        "\u{301}",
        "\u{93e}",
        "😀",
        "\u{0}",
        "\t",
    ]
    .iter()
    .map(|input| (*input).to_owned())
    .collect();
    inputs.push("a".repeat(10_000));
    inputs.push(vec!["word"; 40].join(" "));
    inputs
}

fn generated_inputs(count: usize) -> Vec<String> {
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |bound: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) as usize) % bound
    };
    (0..count)
        .map(|_| {
            let parts = 1 + next(8);
            (0..parts)
                .map(|_| {
                    format!(
                        "{}{}",
                        FRAGMENTS[next(FRAGMENTS.len())],
                        SEPARATORS[next(SEPARATORS.len())]
                    )
                })
                .collect()
        })
        .collect()
}

fn catalog_with_one_indexed_message() -> (TempDir, Catalog<'static>) {
    let (root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);
    catalog
        .search()
        .index(&digest, &text("invoice café", "word a foo"))
        .unwrap();
    (root, catalog)
}

#[test]
fn hostile_queries_never_fail() {
    let (_root, catalog) = catalog_with_one_indexed_message();
    let search = catalog.search();

    for input in hostile_inputs() {
        let outcome = search.search(&input, first_page(10));
        assert!(
            outcome.is_ok(),
            "query {:?} failed: {:?}",
            input.chars().take(40).collect::<String>(),
            outcome.err()
        );
    }
}

#[test]
fn generated_queries_never_fail() {
    let (_root, catalog) = catalog_with_one_indexed_message();
    let search = catalog.search();

    for input in generated_inputs(3000) {
        let outcome = search.search(&input, first_page(10));
        assert!(
            outcome.is_ok(),
            "query {input:?} failed: {:?}",
            outcome.err()
        );
    }
}

#[test]
fn hostile_text_is_indexed_without_error() {
    let (_root, catalog) = new_catalog();
    let digest = seed_message(&catalog, 1, 1);

    for input in hostile_inputs() {
        let indexed = catalog.search().index(&digest, &text(&input, &input));
        assert!(indexed.is_ok());
    }
    assert_fts_integrity(&catalog);
}

#[test]
fn or_keyword_is_a_literal_word_and_not_an_alternative() {
    let (_root, catalog) = new_catalog();
    let search = catalog.search();
    let invoice_only = seed_message(&catalog, 1, 1);
    let all_three_words = seed_message(&catalog, 2, 1);
    search.index(&invoice_only, &text("", "invoice")).unwrap();
    search
        .index(&all_three_words, &text("", "invoice or zzz"))
        .unwrap();

    let results = search.search("invoice OR zzz", first_page(10)).unwrap();

    assert_eq!(digests(&results), [all_three_words]);
}

#[test]
fn column_prefix_is_matched_as_literal_words_and_not_as_a_column_filter() {
    let (_root, catalog) = new_catalog();
    let search = catalog.search();
    let foo_in_subject_column = seed_message(&catalog, 1, 1);
    let both_words_in_body = seed_message(&catalog, 2, 1);
    search
        .index(&foo_in_subject_column, &text("foo", "unrelated"))
        .unwrap();
    search
        .index(&both_words_in_body, &text("other", "subject foo"))
        .unwrap();

    let results = search.search("subject:foo", first_page(10)).unwrap();

    assert_eq!(digests(&results), [both_words_in_body]);
}
