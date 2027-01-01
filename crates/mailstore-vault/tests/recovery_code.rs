use mailstore_vault::{RecoveryCode, VaultError};
use secrecy::ExposeSecret;

const PRINTABLE: &str = "0011-2233-4455-6677-8899-AABB-CCDD-EEFF";

fn printable_of(text: &str) -> Result<String, VaultError> {
    let code = RecoveryCode::parse(text)?;
    Ok(code.to_printable().expose_secret().to_owned())
}

#[test]
fn printable_code_has_eight_groups_of_four_uppercase_hex() {
    assert_eq!(
        printable_of("00112233445566778899aabbccddeeff").unwrap(),
        PRINTABLE
    );
}

#[test]
fn parse_accepts_lowercase_spaces_and_missing_dashes() {
    assert_eq!(
        printable_of("0011 2233-4455 6677 8899aabb ccdd-eeff").unwrap(),
        PRINTABLE
    );
}

#[test]
fn parse_round_trips_printable_form() {
    assert_eq!(printable_of(PRINTABLE).unwrap(), PRINTABLE);
}

#[test]
fn parse_rejects_wrong_length() {
    for text in [
        "00112233445566778899aabbccddeef",
        "00112233445566778899aabbccddeeff0",
        "",
    ] {
        assert!(
            matches!(
                RecoveryCode::parse(text),
                Err(VaultError::MalformedRecoveryCode)
            ),
            "{text:?}"
        );
    }
}

#[test]
fn parse_rejects_non_hex() {
    let text = "G011-2233-4455-6677-8899-AABB-CCDD-EEFF";
    assert!(matches!(
        RecoveryCode::parse(text),
        Err(VaultError::MalformedRecoveryCode)
    ));
}

#[test]
fn parse_rejects_multibyte_characters() {
    let text = "0011-2233-4455-6677-8899-AABB-CCDD-EE\u{e9}";
    assert!(matches!(
        RecoveryCode::parse(text),
        Err(VaultError::MalformedRecoveryCode)
    ));
}

#[test]
fn parse_rejects_a_long_input_of_separators_and_digits() {
    let text = format!("{PRINTABLE}-{PRINTABLE}");
    assert!(matches!(
        RecoveryCode::parse(&text),
        Err(VaultError::MalformedRecoveryCode)
    ));
}
