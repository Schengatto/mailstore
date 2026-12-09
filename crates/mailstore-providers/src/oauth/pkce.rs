use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::error::OAuthError;

const RANDOM_BYTE_COUNT: usize = 32;

fn random_token() -> Result<SecretString, OAuthError> {
    let mut bytes = [0_u8; RANDOM_BYTE_COUNT];
    getrandom::fill(&mut bytes).map_err(|_| OAuthError::RandomUnavailable)?;
    Ok(SecretString::from(URL_SAFE_NO_PAD.encode(bytes)))
}

pub struct PkceVerifier(SecretString);

impl PkceVerifier {
    pub fn generate() -> Result<Self, OAuthError> {
        random_token().map(Self)
    }

    pub fn challenge(&self) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(self.expose().as_bytes()))
    }

    pub(crate) fn expose(&self) -> &str {
        self.0.expose_secret()
    }

    #[cfg(test)]
    fn from_verifier_text(text: &str) -> Self {
        Self(SecretString::from(text.to_owned()))
    }
}

impl fmt::Debug for PkceVerifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PkceVerifier")
    }
}

pub struct AuthorizationState(SecretString);

impl AuthorizationState {
    pub fn generate() -> Result<Self, OAuthError> {
        random_token().map(Self)
    }

    pub fn matches(&self, received: &str) -> bool {
        self.expose().as_bytes().ct_eq(received.as_bytes()).into()
    }

    pub(crate) fn expose(&self) -> &str {
        self.0.expose_secret()
    }
}

impl fmt::Debug for AuthorizationState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AuthorizationState")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_base64url(text: &str) -> bool {
        text.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }

    #[test]
    fn challenge_matches_rfc_7636_appendix_b() {
        let verifier =
            PkceVerifier::from_verifier_text("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");

        assert_eq!(
            verifier.challenge(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifier_is_43_base64url_characters() {
        let verifier = PkceVerifier::generate().unwrap();

        assert_eq!(verifier.expose().len(), 43);
        assert!(is_base64url(verifier.expose()));
    }

    #[test]
    fn challenge_differs_from_verifier() {
        let verifier = PkceVerifier::generate().unwrap();

        assert_ne!(verifier.challenge(), verifier.expose());
    }

    #[test]
    fn state_is_43_base64url_characters() {
        let state = AuthorizationState::generate().unwrap();

        assert_eq!(state.expose().len(), 43);
        assert!(is_base64url(state.expose()));
    }

    #[test]
    fn state_matches_itself() {
        let state = AuthorizationState::generate().unwrap();

        assert!(state.matches(state.expose()));
    }

    #[test]
    fn state_rejects_one_changed_character() {
        let state = AuthorizationState::generate().unwrap();
        let replacement = if state.expose().starts_with('A') {
            'B'
        } else {
            'A'
        };
        let changed = format!("{replacement}{}", &state.expose()[1..]);

        assert!(!state.matches(&changed));
    }

    #[test]
    fn state_rejects_prefix_and_empty() {
        let state = AuthorizationState::generate().unwrap();

        assert!(!state.matches(&state.expose()[..42]));
        assert!(!state.matches(""));
    }

    #[test]
    fn debug_hides_the_value() {
        let verifier = PkceVerifier::generate().unwrap();
        let state = AuthorizationState::generate().unwrap();

        assert!(!format!("{verifier:?}").contains(verifier.expose()));
        assert!(!format!("{state:?}").contains(state.expose()));
    }
}
