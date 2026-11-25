use mailstore_store::DeviceId;

#[cfg(test)]
fn stored_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn created_id_is_reloaded_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device-id");
    let created = DeviceId::load_or_create(&path).unwrap();
    assert_eq!(DeviceId::load_or_create(&path).unwrap(), created);
    assert_eq!(stored_text(&path).trim(), created.to_hex());
}

#[test]
fn uppercase_stored_id_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device-id");
    let hex = "AB".repeat(16);
    std::fs::write(&path, &hex).unwrap();
    let loaded = DeviceId::load_or_create(&path).unwrap();
    assert_eq!(loaded.to_hex(), hex.to_lowercase());
    assert_eq!(stored_text(&path), hex);
}

#[test]
fn invalid_content_is_replaced_with_a_valid_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device-id");
    for garbage in [
        &b"not an id"[..],
        &b""[..],
        &[0xff, 0xfe, 0x00][..],
        &[b'a'; 4096][..],
    ] {
        std::fs::write(&path, garbage).unwrap();
        let replaced = DeviceId::load_or_create(&path).unwrap();
        assert_eq!(
            DeviceId::from_hex(stored_text(&path).trim()),
            Some(replaced)
        );
        assert_eq!(DeviceId::load_or_create(&path).unwrap(), replaced);
    }
}

#[test]
fn unreadable_path_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(DeviceId::load_or_create(dir.path()).is_err());
}
