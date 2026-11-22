use base64ct::{Base64, Encoding};
use mailstore_vault::{
    Argon2idParams, Credential, Dek, RecoveryCode, VaultError, VaultHeader, VaultMode,
    create_encrypted_vault, create_plaintext_vault, derive_subkeys,
};
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use support::{
    db_key_bytes, header_value, new_vault, open_sample, parse_value, seal_sample, secret,
};

#[cfg(test)]
mod support {
    use chacha20poly1305::aead::Aead;
    use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
    use mailstore_vault::{
        Argon2idParams, CreatedVault, Dek, VaultHeader, create_encrypted_vault, derive_subkeys,
    };
    use secrecy::{ExposeSecret, SecretBox, SecretString};
    use serde_json::Value;

    pub const TEST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };
    const SAMPLE_NONCE: [u8; 24] = [9; 24];

    pub fn secret(text: &str) -> SecretString {
        SecretString::from(text)
    }

    pub fn new_vault(password: &str) -> CreatedVault {
        create_encrypted_vault(&secret(password), TEST_PARAMS).unwrap()
    }

    fn sample_cipher(key: &SecretBox<[u8; 32]>) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new_from_slice(key.expose_secret()).unwrap()
    }

    pub fn seal_sample(key: &SecretBox<[u8; 32]>, plaintext: &[u8]) -> Vec<u8> {
        sample_cipher(key)
            .encrypt(&XNonce::from(SAMPLE_NONCE), plaintext)
            .unwrap()
    }

    pub fn open_sample(key: &SecretBox<[u8; 32]>, ciphertext: &[u8]) -> Vec<u8> {
        sample_cipher(key)
            .decrypt(&XNonce::from(SAMPLE_NONCE), ciphertext)
            .unwrap()
    }

    pub fn db_key_bytes(dek: &Dek, header: &VaultHeader) -> [u8; 32] {
        *derive_subkeys(dek, header.archive_id())
            .unwrap()
            .db_key()
            .expose_secret()
    }

    pub fn header_value(header: &VaultHeader) -> Value {
        serde_json::from_slice(&header.to_json().unwrap()).unwrap()
    }

    pub fn parse_value(value: &Value) -> VaultHeader {
        VaultHeader::from_json(&serde_json::to_vec(value).unwrap()).unwrap()
    }
}

const TEST_PARAMS: Argon2idParams = support::TEST_PARAMS;

fn zeroed_base64(length: usize) -> Value {
    Value::String(Base64::encode_string(&vec![0u8; length]))
}

fn unlock_with_password(header: &VaultHeader, password: &str) -> Result<Dek, VaultError> {
    header.unlock(Credential::Password(&secret(password)))
}

#[test]
fn created_header_has_password_slot_then_recovery_slot() {
    let created = new_vault("correct horse");
    let value = header_value(&created.header);
    assert_eq!(created.header.mode(), VaultMode::Encrypted);
    assert_eq!(value["slots"][0]["kind"], "password");
    assert_eq!(value["slots"][1]["kind"], "recovery");
}

#[test]
fn unlock_with_password_returns_the_created_dek() {
    let created = new_vault("correct horse");
    let dek = unlock_with_password(&created.header, "correct horse").unwrap();
    assert_eq!(
        db_key_bytes(&dek, &created.header),
        db_key_bytes(&created.dek, &created.header)
    );
}

#[test]
fn unlock_with_wrong_password_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let result = unlock_with_password(&created.header, "wrong horse");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn unlock_with_recovery_code_returns_same_subkeys_as_password() {
    let created = new_vault("correct horse");
    let by_password = unlock_with_password(&created.header, "correct horse").unwrap();
    let by_code = created
        .header
        .unlock(Credential::RecoveryCode(&created.recovery_code))
        .unwrap();
    assert_eq!(
        db_key_bytes(&by_code, &created.header),
        db_key_bytes(&by_password, &created.header)
    );
}

#[test]
fn unlock_with_wrong_recovery_code_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let other_code = new_vault("other").recovery_code;
    let result = created.header.unlock(Credential::RecoveryCode(&other_code));
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn unlock_with_recovery_code_without_recovery_slot_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["slots"].as_array_mut().unwrap().pop();
    let header = parse_value(&value);
    let result = header.unlock(Credential::RecoveryCode(&created.recovery_code));
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn unlock_plaintext_vault_returns_not_encrypted() {
    let header = create_plaintext_vault().unwrap();
    let result = unlock_with_password(&header, "anything");
    assert!(matches!(result, Err(VaultError::NotEncrypted)));
}

#[test]
fn plaintext_vault_has_no_slots_and_round_trips() {
    let header = create_plaintext_vault().unwrap();
    let reparsed = VaultHeader::from_json(&header.to_json().unwrap()).unwrap();
    assert_eq!(reparsed.mode(), VaultMode::Plaintext);
    assert_eq!(reparsed, header);
    assert!(
        header_value(&header)["slots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn create_with_empty_password_returns_empty_password() {
    let result = create_encrypted_vault(&secret(""), TEST_PARAMS);
    assert!(matches!(result, Err(VaultError::EmptyPassword)));
}

#[test]
fn create_with_whitespace_only_password_unlocks_with_same_password() {
    let created = new_vault("   ");
    assert!(unlock_with_password(&created.header, "   ").is_ok());
}

#[test]
fn create_with_out_of_bounds_params_returns_kdf_params_out_of_bounds() {
    let params = Argon2idParams {
        memory_kib: 19_455,
        ..TEST_PARAMS
    };
    let result = create_encrypted_vault(&secret("correct horse"), params);
    assert!(matches!(result, Err(VaultError::KdfParamsOutOfBounds)));
}

#[test]
fn nfd_password_unlocks_vault_created_with_nfc() {
    let created = new_vault("caf\u{e9}");
    assert!(unlock_with_password(&created.header, "cafe\u{301}").is_ok());
}

#[test]
fn printed_recovery_code_parses_back_and_unlocks() {
    let created = new_vault("correct horse");
    let printed = created.recovery_code.to_printable();
    let parsed = RecoveryCode::parse(printed.expose_secret()).unwrap();
    let dek = created
        .header
        .unlock(Credential::RecoveryCode(&parsed))
        .unwrap();
    assert_eq!(
        db_key_bytes(&dek, &created.header),
        db_key_bytes(&created.dek, &created.header)
    );
}

#[test]
fn password_change_keeps_data_readable() {
    let mut created = new_vault("old pass");
    let subkeys = derive_subkeys(&created.dek, created.header.archive_id()).unwrap();
    let ciphertext = seal_sample(subkeys.blob_key(), b"message body");
    created
        .header
        .change_password(
            Credential::Password(&secret("old pass")),
            &secret("new pass"),
            TEST_PARAMS,
        )
        .unwrap();
    let reparsed = VaultHeader::from_json(&created.header.to_json().unwrap()).unwrap();
    let dek = unlock_with_password(&reparsed, "new pass").unwrap();
    let reopened = derive_subkeys(&dek, reparsed.archive_id()).unwrap();
    assert_eq!(
        open_sample(reopened.blob_key(), &ciphertext),
        b"message body"
    );
    assert!(matches!(
        unlock_with_password(&reparsed, "old pass"),
        Err(VaultError::InvalidCredentials)
    ));
}

#[test]
fn password_change_with_recovery_code_resets_forgotten_password() {
    let mut created = new_vault("forgotten");
    created
        .header
        .change_password(
            Credential::RecoveryCode(&created.recovery_code),
            &secret("fresh pass"),
            TEST_PARAMS,
        )
        .unwrap();
    let dek = unlock_with_password(&created.header, "fresh pass").unwrap();
    assert_eq!(
        db_key_bytes(&dek, &created.header),
        db_key_bytes(&created.dek, &created.header)
    );
    assert!(unlock_with_password(&created.header, "forgotten").is_err());
}

#[test]
fn password_change_keeps_recovery_code_valid() {
    let mut created = new_vault("old pass");
    let recovery_slot_before = header_value(&created.header)["slots"][1].clone();
    created
        .header
        .change_password(
            Credential::Password(&secret("old pass")),
            &secret("new pass"),
            TEST_PARAMS,
        )
        .unwrap();
    assert_eq!(
        header_value(&created.header)["slots"][1],
        recovery_slot_before
    );
    let dek = created
        .header
        .unlock(Credential::RecoveryCode(&created.recovery_code))
        .unwrap();
    assert_eq!(
        db_key_bytes(&dek, &created.header),
        db_key_bytes(&created.dek, &created.header)
    );
}

#[test]
fn password_change_with_wrong_current_password_leaves_header_unchanged() {
    let mut created = new_vault("old pass");
    let before = created.header.clone();
    let result = created.header.change_password(
        Credential::Password(&secret("wrong")),
        &secret("new pass"),
        TEST_PARAMS,
    );
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    assert_eq!(created.header, before);
}

#[test]
fn password_change_to_empty_password_returns_empty_password() {
    let mut created = new_vault("old pass");
    let result = created.header.change_password(
        Credential::Password(&secret("old pass")),
        &secret(""),
        TEST_PARAMS,
    );
    assert!(matches!(result, Err(VaultError::EmptyPassword)));
}

#[test]
fn change_password_with_out_of_bounds_params_returns_kdf_params_out_of_bounds_before_unlock() {
    let mut created = new_vault("old pass");
    let params = Argon2idParams {
        memory_kib: 19_455,
        ..TEST_PARAMS
    };
    let result = created.header.change_password(
        Credential::Password(&secret("wrong")),
        &secret("new pass"),
        params,
    );
    assert!(matches!(result, Err(VaultError::KdfParamsOutOfBounds)));
}

#[test]
fn password_change_on_plaintext_vault_returns_not_encrypted() {
    let mut header = create_plaintext_vault().unwrap();
    let result = header.change_password(
        Credential::Password(&secret("old pass")),
        &secret("new pass"),
        TEST_PARAMS,
    );
    assert!(matches!(result, Err(VaultError::NotEncrypted)));
}

#[test]
fn tampered_archive_id_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["archive_id"] = json!("00000000000000000000000000000000");
    let result = unlock_with_password(&parse_value(&value), "correct horse");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn tampered_iterations_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["slots"][0]["argon2id"]["iterations"] = json!(2);
    let result = unlock_with_password(&parse_value(&value), "correct horse");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn tampered_password_salt_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["slots"][0]["salt"] = zeroed_base64(16);
    let result = unlock_with_password(&parse_value(&value), "correct horse");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn tampered_password_nonce_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["slots"][0]["nonce"] = zeroed_base64(24);
    let result = unlock_with_password(&parse_value(&value), "correct horse");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn tampered_recovery_slot_returns_invalid_credentials() {
    let created = new_vault("correct horse");
    let mut value = header_value(&created.header);
    value["slots"][1]["salt"] = zeroed_base64(16);
    let header = parse_value(&value);
    let result = header.unlock(Credential::RecoveryCode(&created.recovery_code));
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}

#[test]
fn password_slot_from_other_archive_returns_invalid_credentials() {
    let vault_a = new_vault("shared pass");
    let vault_b = new_vault("shared pass");
    let mut value_b = header_value(&vault_b.header);
    value_b["slots"][0] = header_value(&vault_a.header)["slots"][0].clone();
    let result = unlock_with_password(&parse_value(&value_b), "shared pass");
    assert!(matches!(result, Err(VaultError::InvalidCredentials)));
}
