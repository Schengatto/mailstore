use std::fs;
use std::time::{Duration, Instant};

use mailstore_legacy::{ExposeSecret, LegacyCredential, LegacyDataDir, LegacyError, SecretString};
use tempfile::TempDir;

use crate::support::{copy_of, fixture, master_password};

const N_OFFSET: usize = 40;
const R_OFFSET: usize = 44;

#[cfg(test)]
fn plain_passwords(credentials: &[LegacyCredential]) -> Vec<(i64, &str, &str)> {
    credentials
        .iter()
        .map(|c| {
            (
                c.account_id,
                c.username.as_str(),
                c.password.expose_secret(),
            )
        })
        .collect()
}

#[cfg(test)]
fn read_with_master_password(data: &TempDir) -> Result<Vec<LegacyCredential>, LegacyError> {
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    data_dir.credentials(Some(&master_password()))
}

#[cfg(test)]
fn tampered(change: impl FnOnce(&mut Vec<u8>)) -> LegacyError {
    let data = copy_of("encrypted");
    let file = data.path().join("credentials.enc");
    let mut bytes = fs::read(&file).unwrap();
    change(&mut bytes);
    fs::write(file, bytes).unwrap();
    read_with_master_password(&data).unwrap_err()
}

#[test]
fn plain_credentials_are_read() {
    let data = LegacyDataDir::open(fixture("clean")).unwrap();
    let credentials = data.credentials(None).unwrap();
    assert_eq!(
        plain_passwords(&credentials),
        [
            (1, "alice@example.com", "fixture-password-alice"),
            (2, "bob@example.org", "fixture-password-bob"),
        ]
    );
    assert!(!format!("{credentials:?}").contains("fixture-password"));
}

#[test]
fn encrypted_credentials_win_over_plain_ones() {
    for name in ["encrypted", "encrypted-default-cost"] {
        let data = LegacyDataDir::open(fixture(name)).unwrap();
        let credentials = data.credentials(Some(&master_password())).unwrap();
        assert_eq!(
            plain_passwords(&credentials),
            [(1, "alice@example.com", "sealed-password-alice")]
        );
    }
}

#[test]
fn encrypted_credentials_require_the_right_password() {
    let data = LegacyDataDir::open(fixture("encrypted")).unwrap();
    let missing = data.credentials(None);
    assert!(matches!(missing, Err(LegacyError::PasswordRequired)));
    let wrong = data.credentials(Some(&SecretString::from("not-it")));
    assert!(matches!(wrong, Err(LegacyError::WrongPasswordOrCorrupt)));
}

#[test]
fn damaged_encrypted_files_give_typed_errors() {
    let altered = tampered(|bytes| *bytes.last_mut().unwrap() ^= 1);
    assert!(matches!(altered, LegacyError::WrongPasswordOrCorrupt));
    let truncated = tampered(|bytes| bytes.truncate(79));
    assert!(matches!(truncated, LegacyError::CredentialsTruncated));
    let empty = tampered(Vec::clear);
    assert!(matches!(empty, LegacyError::CredentialsTruncated));
    let foreign = tampered(|bytes| bytes[0] = b'X');
    assert!(matches!(foreign, LegacyError::CredentialsBadMagic));
}

#[test]
fn excessive_key_derivation_parameters_are_refused_without_deriving() {
    for (n, r) in [(1_u32 << 21, 8_u32), (1 << 20, 32), (0, 8)] {
        let started = Instant::now();
        let error = tampered(|bytes| {
            bytes[N_OFFSET..N_OFFSET + 4].copy_from_slice(&n.to_le_bytes());
            bytes[R_OFFSET..R_OFFSET + 4].copy_from_slice(&r.to_le_bytes());
        });
        assert!(matches!(error, LegacyError::ScryptParametersOutOfBounds));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}

#[test]
fn unreadable_plain_files_give_typed_errors_without_content() {
    let data = copy_of("clean");
    let file = data.path().join("credentials.json");
    fs::write(&file, r#"{"version":2,"entries":[]}"#).unwrap();
    let newer = read_with_master_password(&data);
    assert!(matches!(
        newer,
        Err(LegacyError::UnsupportedCredentialsVersion)
    ));
    fs::write(&file, r#"{"version":1,"credentials":"private-value"}"#).unwrap();
    let error = read_with_master_password(&data).unwrap_err();
    assert!(matches!(error, LegacyError::CredentialsMalformed));
    assert!(!format!("{error} {error:?}").contains("private-value"));
    fs::write(&file, vec![b' '; 1024 * 1024 + 1]).unwrap();
    let oversized = read_with_master_password(&data);
    assert!(matches!(oversized, Err(LegacyError::CredentialsTooLarge)));
}
