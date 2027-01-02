use mailstore_vault::{ArchiveId, Dek, VaultError, derive_subkeys};
use secrecy::{ExposeSecret, SecretBox};

fn known_dek() -> Dek {
    Dek::from_bytes(&core::array::from_fn(|index| index as u8))
}

fn known_archive_id() -> ArchiveId {
    ArchiveId::from_bytes(core::array::from_fn(|index| 0xa0 + index as u8))
}

fn hex(key: &SecretBox<[u8; 32]>) -> String {
    base16ct::lower::encode_string(key.expose_secret())
}

#[test]
fn derive_subkeys_matches_independent_hkdf_vectors() {
    let subkeys = derive_subkeys(&known_dek(), &known_archive_id()).unwrap();
    assert_eq!(
        hex(subkeys.db_key()),
        "4c423ca2e47dd46168079b22467ef0131f4146b7f4b5d84723af01462313c60f"
    );
    assert_eq!(
        hex(subkeys.blob_key()),
        "1234302c749cd008b7c9ef7f0ed0efe5c53261378a4d0ff770eb581415c3b8b8"
    );
    assert_eq!(
        hex(subkeys.blob_name_key()),
        "856ccd1cf7edf43020a2164912650a0595ad3929e583ea71ca20d040a39e5bb0"
    );
}

#[test]
fn derive_subkeys_differs_per_archive_id() {
    let other_id = ArchiveId::from_bytes([7; 16]);
    let first = derive_subkeys(&known_dek(), &known_archive_id()).unwrap();
    let second = derive_subkeys(&known_dek(), &other_id).unwrap();
    assert_ne!(hex(first.db_key()), hex(second.db_key()));
}

#[test]
fn archive_id_hex_round_trips() {
    let archive_id = ArchiveId::generate().unwrap();
    assert_eq!(
        ArchiveId::from_hex(&archive_id.to_hex()).unwrap(),
        archive_id
    );
    assert_eq!(
        known_archive_id().to_hex(),
        "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf"
    );
}

#[test]
fn archive_id_from_hex_rejects_wrong_length() {
    let valid = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    let wrong_lengths = [
        &valid[..31],
        &valid[..30],
        &valid[..28],
        "",
        &format!("{valid}ab"),
    ];
    for hex in wrong_lengths {
        let error = ArchiveId::from_hex(hex).unwrap_err();
        assert!(matches!(error, VaultError::MalformedHeader(_)), "{hex:?}");
    }
}

#[test]
fn archive_id_serializes_as_hex_string() {
    let json = serde_json::to_string(&known_archive_id()).unwrap();
    assert_eq!(json, "\"a0a1a2a3a4a5a6a7a8a9aaabacadaeaf\"");
    assert_eq!(
        serde_json::from_str::<ArchiveId>(&json).unwrap(),
        known_archive_id()
    );
}

#[test]
fn generated_deks_differ() {
    let archive_id = known_archive_id();
    let first = derive_subkeys(&Dek::generate().unwrap(), &archive_id).unwrap();
    let second = derive_subkeys(&Dek::generate().unwrap(), &archive_id).unwrap();
    assert_ne!(hex(first.db_key()), hex(second.db_key()));
}

#[test]
fn invalid_credentials_message_is_lowercase_without_period() {
    assert_eq!(
        VaultError::InvalidCredentials.to_string(),
        "wrong credential or tampered vault header"
    );
}
