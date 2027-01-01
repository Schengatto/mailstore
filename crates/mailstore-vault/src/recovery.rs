use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretBox, SecretString};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::VaultError;
use crate::keys::expand_subkey;
use crate::random::fill_random;
use crate::secret_bytes::init_secret_bytes;

const RECOVERY_KEK_INFO: &[u8] = b"mailstore/v1/recovery-kek";
const CODE_BYTES: usize = 16;
const DIGIT_COUNT: usize = CODE_BYTES * 2;
const BYTES_PER_GROUP: usize = 2;
const PRINTABLE_LENGTH: usize = DIGIT_COUNT + CODE_BYTES / BYTES_PER_GROUP - 1;
const UPPER_HEX_DIGITS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
];

#[derive(Debug)]
pub struct RecoveryCode(SecretBox<[u8; CODE_BYTES]>);

impl RecoveryCode {
    pub(crate) fn generate() -> Result<Self, VaultError> {
        init_secret_bytes(|bytes| fill_random(bytes)).map(Self)
    }

    pub fn parse(text: &str) -> Result<Self, VaultError> {
        let mut digits = Zeroizing::new([0u8; DIGIT_COUNT]);
        collect_digits(text, &mut digits)?;
        init_secret_bytes(|bytes| {
            let decoded = base16ct::mixed::decode(digits.as_slice(), bytes.as_mut_slice())
                .map_err(|_| VaultError::MalformedRecoveryCode)?;
            if decoded.len() == CODE_BYTES {
                Ok(())
            } else {
                Err(VaultError::MalformedRecoveryCode)
            }
        })
        .map(Self)
    }

    pub fn to_printable(&self) -> SecretString {
        let mut printable = String::with_capacity(PRINTABLE_LENGTH);
        for (index, byte) in self.0.expose_secret().iter().enumerate() {
            if index > 0 && index % BYTES_PER_GROUP == 0 {
                printable.push('-');
            }
            printable.push(UPPER_HEX_DIGITS[usize::from(byte >> 4)]);
            printable.push(UPPER_HEX_DIGITS[usize::from(byte & 0x0f)]);
        }
        SecretString::from(printable)
    }
}

fn collect_digits(text: &str, digits: &mut [u8; DIGIT_COUNT]) -> Result<(), VaultError> {
    let mut count = 0;
    let significant = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace() && *byte != b'-');
    for byte in significant {
        let slot = digits
            .get_mut(count)
            .ok_or(VaultError::MalformedRecoveryCode)?;
        *slot = byte;
        count += 1;
    }
    if count == DIGIT_COUNT {
        Ok(())
    } else {
        Err(VaultError::MalformedRecoveryCode)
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
