use std::collections::HashSet;

use mailstore_providers::{AuthorizationState, PkceVerifier};

fn is_base64url(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[test]
fn challenge_is_43_base64url_characters() {
    let challenge = PkceVerifier::generate().unwrap().challenge();

    assert_eq!(challenge.len(), 43);
    assert!(is_base64url(&challenge));
}

#[test]
fn challenge_is_stable_for_one_verifier() {
    let verifier = PkceVerifier::generate().unwrap();

    assert_eq!(verifier.challenge(), verifier.challenge());
}

#[test]
fn two_verifiers_differ() {
    let challenges: HashSet<String> = (0..8)
        .map(|_| PkceVerifier::generate().unwrap().challenge())
        .collect();

    assert_eq!(challenges.len(), 8);
}

#[test]
fn unrelated_states_do_not_match() {
    let state = AuthorizationState::generate().unwrap();

    assert!(!state.matches("not-the-state"));
    assert!(!state.matches(""));
    assert!(!AuthorizationState::generate().unwrap().matches("x"));
}

#[test]
fn debug_output_names_only_the_type() {
    let verifier = PkceVerifier::generate().unwrap();
    let state = AuthorizationState::generate().unwrap();

    assert_eq!(format!("{verifier:?}"), "PkceVerifier");
    assert_eq!(format!("{state:?}"), "AuthorizationState");
}
