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
