const MAX_QUERY_TERMS: usize = 32;

fn quote(word: &str) -> String {
    format!("\"{}\"", word.replace('"', "\"\""))
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn escape_query(raw: &str) -> Option<String> {
    let mut terms: Vec<String> = raw
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(MAX_QUERY_TERMS)
        .map(|word| quote(&word))
        .collect();
    terms.last_mut()?.push('*');
    Some(terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_become_quoted_terms_with_a_prefix_on_the_last() {
        assert_eq!(
            escape_query("quarterly invoice").as_deref(),
            Some("\"quarterly\" \"invoice\"*")
        );
    }

    #[test]
    fn single_word_gets_the_prefix_marker() {
        assert_eq!(escape_query("inv").as_deref(), Some("\"inv\"*"));
    }

    #[test]
    fn double_quote_inside_a_word_is_doubled() {
        assert_eq!(escape_query("say\"hi").as_deref(), Some("\"say\"\"hi\"*"));
    }

    #[test]
    fn operator_keywords_become_literal_terms() {
        for keyword in ["AND", "OR", "NOT", "NEAR"] {
            assert_eq!(
                escape_query(&format!("foo {keyword} bar")).as_deref(),
                Some(format!("\"foo\" \"{keyword}\" \"bar\"*").as_str()),
                "{keyword}"
            );
        }
    }

    #[test]
    fn column_prefix_becomes_a_literal_term() {
        assert_eq!(
            escape_query("subject:foo").as_deref(),
            Some("\"subject:foo\"*")
        );
    }

    #[test]
    fn near_group_becomes_literal_terms() {
        assert_eq!(
            escape_query("NEAR(a b)").as_deref(),
            Some("\"NEAR(a\" \"b)\"*")
        );
    }

    #[test]
    fn parentheses_and_operator_symbols_stay_inside_quotes() {
        assert_eq!(
            escape_query("(foo) ^bar +baz -qux star*").as_deref(),
            Some("\"(foo)\" \"^bar\" \"+baz\" \"-qux\" \"star*\"*")
        );
    }

    #[test]
    fn punctuation_only_words_are_dropped() {
        assert_eq!(escape_query("-- foo ()").as_deref(), Some("\"foo\"*"));
        assert_eq!(escape_query("*** ---"), None);
        assert_eq!(escape_query("\"\""), None);
    }

    #[test]
    fn empty_and_blank_input_yield_nothing() {
        assert_eq!(escape_query(""), None);
        assert_eq!(escape_query("  \t\n \u{a0} "), None);
    }

    #[test]
    fn whitespace_control_characters_separate_words() {
        assert_eq!(
            escape_query("foo\tbar").as_deref(),
            Some("\"foo\" \"bar\"*")
        );
        assert_eq!(
            escape_query("foo\nbar").as_deref(),
            Some("\"foo\" \"bar\"*")
        );
    }

    #[test]
    fn non_whitespace_control_characters_are_removed_from_words() {
        assert_eq!(
            escape_query("fo\u{0007}o\u{0}").as_deref(),
            Some("\"foo\"*")
        );
        assert_eq!(escape_query("\u{0}\u{1}"), None);
        assert_eq!(escape_query("\u{7} foo").as_deref(), Some("\"foo\"*"));
    }

    #[test]
    fn only_the_first_thirty_two_words_are_kept() {
        let words: Vec<String> = (0..40).map(|index| format!("w{index}")).collect();

        let expression = escape_query(&words.join(" ")).expect("terms survive");

        let terms: Vec<&str> = expression.split(' ').collect();
        assert_eq!(terms.len(), MAX_QUERY_TERMS);
        assert_eq!(terms[0], "\"w0\"");
        assert_eq!(terms[MAX_QUERY_TERMS - 1], "\"w31\"*");
    }

    #[test]
    fn dropped_words_do_not_count_toward_the_cap() {
        let mut words = vec!["--"; 10];
        words.extend(["a"; 32]);

        let expression = escape_query(&words.join(" ")).expect("terms survive");

        assert_eq!(expression.split(' ').count(), MAX_QUERY_TERMS);
    }

    #[test]
    fn accented_and_non_latin_words_are_kept_verbatim() {
        assert_eq!(
            escape_query("Café perché 東京").as_deref(),
            Some("\"Café\" \"perché\" \"東京\"*")
        );
    }

    #[test]
    fn prefix_marker_follows_only_the_last_closing_quote() {
        let expression = escape_query("one two three").expect("terms survive");

        assert_eq!(expression.matches('*').count(), 1);
        assert!(expression.ends_with("\"three\"*"));
    }
}
