use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

const WORST_CASE_EXPANSION: usize = 3;

pub(crate) fn nfc_normalized(text: &str) -> Zeroizing<String> {
    let mut normalized = Zeroizing::new(String::with_capacity(
        text.len().saturating_mul(WORST_CASE_EXPANSION),
    ));
    for character in text.nfc() {
        reserve_wiping_old_copy(&mut normalized, character.len_utf8());
        normalized.push(character);
    }
    normalized
}

fn reserve_wiping_old_copy(text: &mut Zeroizing<String>, additional: usize) {
    if text.capacity() - text.len() >= additional {
        return;
    }
    let mut grown = Zeroizing::new(String::with_capacity(text.capacity() * 2 + additional));
    grown.push_str(text);
    *text = grown;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decomposed_text_is_composed() {
        assert_eq!(nfc_normalized("cafe\u{301}").as_str(), "caf\u{e9}");
    }

    #[test]
    fn empty_text_stays_empty() {
        assert_eq!(nfc_normalized("").as_str(), "");
    }

    #[test]
    fn the_preallocated_buffer_holds_an_expanding_text_without_growing() {
        let text = "pass\u{344}word\u{344}".repeat(8);
        let normalized = nfc_normalized(&text);
        assert_eq!(normalized.as_str(), text.nfc().collect::<String>());
        assert!(normalized.len() > text.len());
        assert_eq!(normalized.capacity(), text.len() * WORST_CASE_EXPANSION);
    }

    #[test]
    fn reserve_moves_to_a_larger_buffer_and_keeps_the_content() {
        let mut text = Zeroizing::new(String::with_capacity(4));
        text.push_str("abcd");
        reserve_wiping_old_copy(&mut text, 1);
        assert_eq!(text.as_str(), "abcd");
        assert!(text.capacity() >= 5);
    }

    #[test]
    fn reserve_leaves_a_buffer_with_room_untouched() {
        let mut text = Zeroizing::new(String::with_capacity(16));
        text.push_str("abcd");
        let before = text.as_ptr();
        reserve_wiping_old_copy(&mut text, 2);
        assert_eq!(text.as_ptr(), before);
    }
}
