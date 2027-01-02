use mailstore_vault::{ArchiveId, BlobName, Dek, derive_subkeys};
use sha2::{Digest, Sha256};

fn known_dek() -> Dek {
    Dek::from_bytes(&core::array::from_fn(|index| index as u8))
}

fn known_archive_id() -> ArchiveId {
    ArchiveId::from_bytes(core::array::from_fn(|index| 0xa0 + index as u8))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

#[test]
fn keyed_name_matches_independent_hmac_vectors() {
    let subkeys = derive_subkeys(&known_dek(), &known_archive_id()).unwrap();
    assert_eq!(
        BlobName::keyed(&subkeys, &sha256(b"")).as_str(),
        "6be5fe6f5e3641db8222f6822c3255b36db6371cbec8f8008e392f3f60654939"
    );
    assert_eq!(
        BlobName::keyed(&subkeys, &sha256(b"From: a@example.com\r\n\r\nhello\r\n")).as_str(),
        "eaeb3f92aacb4e37497fbaa2f1895e3e644360238529733339c5a707167a5c89"
    );
}

#[test]
fn plain_name_is_lowercase_hex_sha256() {
    assert_eq!(
        BlobName::plain(&sha256(b"")).as_str(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
