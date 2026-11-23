use secrecy::{ExposeSecret, SecretBox};
use zeroize::Zeroizing;

const STATEMENT_PREFIX: &str = "PRAGMA key = \"x'";
const STATEMENT_SUFFIX: &str = "'\"";
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
const STATEMENT_CAPACITY: usize = 96;

#[derive(Clone, Copy)]
pub enum CatalogKey<'vault> {
    Encrypted(&'vault SecretBox<[u8; 32]>),
    Plaintext,
}

impl CatalogKey<'_> {
    pub(super) fn key_statement(&self) -> Option<Zeroizing<String>> {
        let Self::Encrypted(secret) = self else {
            return None;
        };
        let mut statement = Zeroizing::new(String::with_capacity(STATEMENT_CAPACITY));
        statement.push_str(STATEMENT_PREFIX);
        for byte in secret.expose_secret() {
            statement.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
            statement.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
        }
        statement.push_str(STATEMENT_SUFFIX);
        Some(statement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_key_becomes_a_raw_hex_pragma() {
        let secret = SecretBox::new(Box::new(core::array::from_fn(|index| index as u8 * 7)));
        let statement = CatalogKey::Encrypted(&secret).key_statement().unwrap();
        let expected_hex: String = (0..32u8)
            .map(|index| format!("{:02x}", index * 7))
            .collect();
        assert_eq!(
            statement.as_str(),
            format!("PRAGMA key = \"x'{expected_hex}'\"")
        );
    }

    #[test]
    fn plaintext_has_no_key_statement() {
        assert!(CatalogKey::Plaintext.key_statement().is_none());
    }
}
