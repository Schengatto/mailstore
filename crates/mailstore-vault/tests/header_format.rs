use base64ct::{Base64, Encoding};
use mailstore_vault::{VaultError, VaultHeader, VaultMode};
use serde_json::{Value, json};

const ARCHIVE_ID: &str = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";

fn base64_of_length(length: usize) -> String {
    Base64::encode_string(&vec![7u8; length])
}

fn default_params() -> Value {
    json!({"memory_kib": 65_536, "iterations": 3, "parallelism": 1})
}

fn password_slot(params: Value) -> Value {
    json!({
        "kind": "password",
        "argon2id": params,
        "salt": base64_of_length(16),
        "nonce": base64_of_length(24),
        "wrapped_dek": base64_of_length(48),
    })
}

fn recovery_slot() -> Value {
    json!({
        "kind": "recovery",
        "salt": base64_of_length(16),
        "nonce": base64_of_length(24),
        "wrapped_dek": base64_of_length(48),
    })
}

fn header_json(mode: &str, slots: Vec<Value>) -> Vec<u8> {
    let document = json!({
        "format": "mailstore-vault",
        "version": 1,
        "archive_id": ARCHIVE_ID,
        "mode": mode,
        "slots": slots,
    });
    serde_json::to_vec(&document).unwrap()
}

fn encrypted_header_json(params: Value) -> Vec<u8> {
    header_json("encrypted", vec![password_slot(params)])
}

fn assert_malformed(bytes: &[u8]) {
    assert!(matches!(
        VaultHeader::from_json(bytes),
        Err(VaultError::MalformedHeader(_))
    ));
}

#[test]
fn from_json_accepts_encrypted_header_with_recovery_slot() {
    let bytes = header_json(
        "encrypted",
        vec![password_slot(default_params()), recovery_slot()],
    );
    let header = VaultHeader::from_json(&bytes).unwrap();
    assert_eq!(header.mode(), VaultMode::Encrypted);
    assert_eq!(header.archive_id().to_hex(), ARCHIVE_ID);
}

#[test]
fn from_json_accepts_plaintext_header_without_slots() {
    let header = VaultHeader::from_json(&header_json("plaintext", vec![])).unwrap();
    assert_eq!(header.mode(), VaultMode::Plaintext);
}

#[test]
fn from_json_rejects_newer_version_with_unknown_fields() {
    let bytes = br#"{"format":"mailstore-vault","version":2,"future":true}"#;
    assert!(matches!(
        VaultHeader::from_json(bytes),
        Err(VaultError::UnsupportedVersion(2))
    ));
}

#[test]
fn from_json_rejects_huge_memory_before_hashing() {
    let params = json!({"memory_kib": 4_194_304, "iterations": 3, "parallelism": 1});
    assert!(matches!(
        VaultHeader::from_json(&encrypted_header_json(params)),
        Err(VaultError::KdfParamsOutOfBounds)
    ));
}

#[test]
fn from_json_rejects_zero_iterations() {
    let params = json!({"memory_kib": 65_536, "iterations": 0, "parallelism": 1});
    assert!(matches!(
        VaultHeader::from_json(&encrypted_header_json(params)),
        Err(VaultError::KdfParamsOutOfBounds)
    ));
}

#[test]
fn from_json_rejects_foreign_format_name() {
    let bytes = br#"{"format":"other-vault","version":1}"#;
    assert_malformed(bytes);
}

#[test]
fn from_json_rejects_invalid_json() {
    assert_malformed(b"not json");
}

#[test]
fn from_json_rejects_wrong_salt_length() {
    let mut slot = password_slot(default_params());
    slot["salt"] = json!(base64_of_length(15));
    assert_malformed(&header_json("encrypted", vec![slot]));
}

#[test]
fn from_json_rejects_missing_password_slot() {
    assert_malformed(&header_json("encrypted", vec![recovery_slot()]));
}

#[test]
fn from_json_rejects_two_password_slots() {
    let slots = vec![
        password_slot(default_params()),
        password_slot(default_params()),
    ];
    assert_malformed(&header_json("encrypted", slots));
}

#[test]
fn from_json_rejects_two_recovery_slots() {
    let slots = vec![
        password_slot(default_params()),
        recovery_slot(),
        recovery_slot(),
    ];
    assert_malformed(&header_json("encrypted", slots));
}

#[test]
fn from_json_rejects_plaintext_with_slots() {
    assert_malformed(&header_json(
        "plaintext",
        vec![password_slot(default_params())],
    ));
}

#[test]
fn from_json_rejects_unknown_slot_kind() {
    let mut slot = recovery_slot();
    slot["kind"] = json!("hardware");
    assert_malformed(&header_json(
        "encrypted",
        vec![password_slot(default_params()), slot],
    ));
}

#[test]
fn from_json_rejects_unknown_slot_field() {
    let mut slot = recovery_slot();
    slot["extra"] = json!(true);
    assert_malformed(&header_json(
        "encrypted",
        vec![password_slot(default_params()), slot],
    ));
}

#[test]
fn from_json_rejects_unknown_argon2id_field() {
    let params = json!({"memory_kib": 65_536, "iterations": 3, "parallelism": 1, "extra": 1});
    assert_malformed(&encrypted_header_json(params));
}

#[test]
fn from_json_rejects_unknown_header_field() {
    let mut document: Value =
        serde_json::from_slice(&encrypted_header_json(default_params())).unwrap();
    document["extra"] = json!(true);
    assert_malformed(&serde_json::to_vec(&document).unwrap());
}

#[test]
fn to_json_then_from_json_round_trips() {
    let bytes = header_json(
        "encrypted",
        vec![password_slot(default_params()), recovery_slot()],
    );
    let header = VaultHeader::from_json(&bytes).unwrap();
    let serialized = header.to_json().unwrap();
    let reparsed = VaultHeader::from_json(&serialized).unwrap();
    assert_eq!(reparsed.archive_id(), header.archive_id());
    assert_eq!(reparsed.mode(), header.mode());
    assert_eq!(reparsed.to_json().unwrap(), serialized);
    assert_eq!(serialized.last(), Some(&b'\n'));
}
