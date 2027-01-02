use sha2::{Digest, Sha256};

use crate::error::LegacyError;

const HEX_LENGTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash(String);

impl ContentHash {
    pub fn parse(text: impl Into<String>) -> Result<Self, LegacyError> {
        let text = text.into();
        let is_lowercase_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if text.len() == HEX_LENGTH && text.bytes().all(is_lowercase_hex) {
            Ok(Self(text))
        } else {
            Err(LegacyError::InvalidContentHash)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn matches(&self, content: &[u8]) -> bool {
        base16ct::lower::encode_string(&Sha256::digest(content)) == self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uppercase_short_and_path_like_text_is_rejected() {
        for text in [
            "A".repeat(64),
            "a".repeat(63),
            format!("../{}", "a".repeat(61)),
        ] {
            assert!(matches!(
                ContentHash::parse(text),
                Err(LegacyError::InvalidContentHash)
            ));
        }
    }

    #[test]
    fn hash_matches_only_its_own_content() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let hash = ContentHash::parse(empty).unwrap();
        assert!(hash.matches(b""));
        assert!(!hash.matches(b"x"));
    }
}
