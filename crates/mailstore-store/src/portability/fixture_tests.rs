use super::archive::write_encrypted_archive;
use super::open::verify_archive;

#[test]
fn encrypted_archive_round_trips_in_place() {
    let root = tempfile::tempdir().unwrap();

    let _recovery_code = write_encrypted_archive(root.path());

    verify_archive(root.path());
}
