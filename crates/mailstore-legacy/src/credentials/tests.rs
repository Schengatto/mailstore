use std::fs;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};

use super::kdf::ScryptCost;
use super::*;

const PASSWORD: &str = "test-password";

#[cfg(test)]
fn seal(payload: &str) -> Vec<u8> {
    let (n, r, p) = (1024_u32, 8_u32, 1_u32);
    let (salt, iv) = ([7; 32], [9; 12]);
    let cost = ScryptCost::new(n, r, p).unwrap();
    let key = cost.derive_key(PASSWORD.as_bytes(), &salt).unwrap();
    let sealed = Aes256Gcm::new((&*key).into())
        .encrypt(&Nonce::from(iv), payload.as_bytes())
        .unwrap();
    let mut file = b"MSELCR02".to_vec();
    file.extend_from_slice(&salt);
    for value in [n, r, p] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&iv);
    file.extend_from_slice(&sealed);
    file
}

#[cfg(test)]
fn read_sealed(payload: &str) -> Result<Vec<LegacyCredential>, LegacyError> {
    let data_dir = tempfile::tempdir().unwrap();
    fs::write(data_dir.path().join(ENCRYPTED_FILE), seal(payload)).unwrap();
    read_credentials(data_dir.path(), Some(&SecretString::from(PASSWORD)))
}

#[test]
fn sealed_payload_is_decrypted_and_parsed() {
    let payload = r#"{"version":1,"credentials":[{"account_id":3,"username":"u","password":"p"}]}"#;
    let credentials = read_sealed(payload).unwrap();
    assert_eq!(credentials[0].account_id, 3);
}

#[test]
fn malformed_json_inside_a_valid_file_is_reported_without_content() {
    for payload in [
        "private-value",
        r#"{"version":1,"credentials":"private-value"}"#,
    ] {
        let error = read_sealed(payload).unwrap_err();
        assert!(matches!(error, LegacyError::CredentialsMalformed));
        assert!(!format!("{error} {error:?}").contains("private-value"));
    }
}

#[test]
fn unsupported_version_inside_a_valid_file_is_reported() {
    let result = read_sealed(r#"{"version":2,"credentials":[]}"#);
    assert!(matches!(
        result,
        Err(LegacyError::UnsupportedCredentialsVersion)
    ));
}
