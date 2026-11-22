use mailstore_vault::{Credential, RecoveryCode};
use secrecy::SecretString;
use support::{assert_subkeys_match_expected, committed_header, expected_text};

#[cfg(test)]
mod support {
    use mailstore_vault::{Dek, VaultHeader, derive_subkeys};
    use secrecy::{ExposeSecret, SecretBox};
    use serde_json::Value;

    const HEADER_TEXT: &str = include_str!("vectors/vault-v1.json");
    const EXPECTED_TEXT: &str = include_str!("vectors/vault-v1-expected.json");

    pub fn header_text() -> &'static str {
        HEADER_TEXT
    }

    pub fn expected_text(field: &str) -> String {
        let expected: Value = serde_json::from_str(EXPECTED_TEXT).unwrap();
        expected[field].as_str().unwrap().to_owned()
    }

    pub fn committed_header() -> VaultHeader {
        VaultHeader::from_json(HEADER_TEXT.as_bytes()).unwrap()
    }

    fn hex(key: &SecretBox<[u8; 32]>) -> String {
        base16ct::lower::encode_string(key.expose_secret())
    }

    pub fn assert_subkeys_match_expected(dek: &Dek, header: &VaultHeader) {
        let subkeys = derive_subkeys(dek, header.archive_id()).unwrap();
        assert_eq!(hex(subkeys.db_key()), expected_text("db_key"));
        assert_eq!(hex(subkeys.blob_key()), expected_text("blob_key"));
        assert_eq!(hex(subkeys.blob_name_key()), expected_text("blob_name_key"));
    }
}

#[test]
fn committed_vector_unlocks_with_password_to_expected_subkeys() {
    let header = committed_header();
    let password = SecretString::from(expected_text("password"));
    let dek = header.unlock(Credential::Password(&password)).unwrap();
    assert_subkeys_match_expected(&dek, &header);
}

#[test]
fn committed_vector_unlocks_with_nfc_form_of_password() {
    let header = committed_header();
    let password = SecretString::from("caf\u{e9} correct horse battery staple");
    let dek = header.unlock(Credential::Password(&password)).unwrap();
    assert_subkeys_match_expected(&dek, &header);
}

#[test]
fn committed_vector_unlocks_with_recovery_code_to_expected_subkeys() {
    let header = committed_header();
    let code = RecoveryCode::parse(&expected_text("recovery_code")).unwrap();
    let dek = header.unlock(Credential::RecoveryCode(&code)).unwrap();
    assert_subkeys_match_expected(&dek, &header);
}

#[test]
fn committed_vector_reserializes_byte_identical() {
    let serialized = committed_header().to_json().unwrap();
    assert_eq!(serialized, support::header_text().as_bytes());
}
