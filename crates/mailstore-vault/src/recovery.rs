use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretBox, SecretString};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::VaultError;
use crate::keys::expand_subkey;
use crate::random::random_bytes;

const RECOVERY_KEK_INFO: &[u8] = b"mailstore/v1/recovery-kek";
const GROUP_LENGTH: usize = 4;

#[derive(Debug)]
pub struct RecoveryCode(SecretBox<[u8; 16]>);

impl RecoveryCode {
    pub(crate) fn generate() -> Result<Self, VaultError> {
        random_bytes().map(|bytes| Self(SecretBox::new(Box::new(bytes))))
    }

    pub fn parse(text: &str) -> Result<Self, VaultError> {
        let digits: Zeroizing<String> = Zeroizing::new(
            text.chars()
                .filter(|character| !character.is_ascii_whitespace() && *character != '-')
                .collect(),
        );
        let decoded = Zeroizing::new(
            base16ct::mixed::decode_vec(digits.as_bytes())
                .map_err(|_| VaultError::MalformedRecoveryCode)?,
        );
        let bytes = <[u8; 16]>::try_from(decoded.as_slice())
            .map_err(|_| VaultError::MalformedRecoveryCode)?;
        Ok(Self(SecretBox::new(Box::new(bytes))))
    }

    pub fn to_printable(&self) -> SecretString {
        let digits = Zeroizing::new(base16ct::upper::encode_string(self.0.expose_secret()));
        let mut printable = String::with_capacity(digits.len() + digits.len() / GROUP_LENGTH);
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && index % GROUP_LENGTH == 0 {
                printable.push('-');
            }
            printable.push(digit);
        }
        SecretString::from(printable)
    }
}

pub(crate) fn derive_recovery_kek(
    code: &RecoveryCode,
    salt: &[u8; 16],
) -> Result<SecretBox<[u8; 32]>, VaultError> {
    let hkdf = Hkdf::<Sha256>::new(Some(salt), code.0.expose_secret());
    expand_subkey(&hkdf, RECOVERY_KEK_INFO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_kek_matches_independent_hkdf_vector() {
        let code = RecoveryCode::parse("00112233445566778899aabbccddeeff").unwrap();
        let salt: [u8; 16] = core::array::from_fn(|index| 0xb0 + index as u8);
        let kek = derive_recovery_kek(&code, &salt).unwrap();
        assert_eq!(
            base16ct::lower::encode_string(kek.expose_secret()),
            "b9554edc2d7209decfbfa585a1947e6f1b8175e361cbfc5633b2742ece741bac"
        );
    }

    #[test]
    fn generated_recovery_codes_differ() {
        let first = RecoveryCode::generate().unwrap().to_printable();
        let second = RecoveryCode::generate().unwrap().to_printable();
        assert_ne!(first.expose_secret(), second.expose_secret());
    }
}
