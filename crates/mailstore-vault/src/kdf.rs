use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Params, Version};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::error::VaultError;

const KEK_LENGTH: usize = 32;
const TARGET_MILLIS: u128 = 1000;
const DEFAULT_ITERATIONS: u128 = 3;
const MAX_CALIBRATED_ITERATIONS: u128 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Argon2idParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Argon2idParams {
    pub const DEFAULT: Self = Self {
        memory_kib: 65_536,
        iterations: 3,
        parallelism: 1,
    };

    pub fn validate(&self) -> Result<(), VaultError> {
        let within_bounds = (19_456..=1_048_576).contains(&self.memory_kib)
            && (1..=16).contains(&self.iterations)
            && (1..=4).contains(&self.parallelism);
        if within_bounds {
            Ok(())
        } else {
            Err(VaultError::KdfParamsOutOfBounds)
        }
    }
}

pub fn calibrate(default_elapsed: Duration) -> Argon2idParams {
    let elapsed_millis = default_elapsed.as_millis();
    let iterations = if elapsed_millis == 0 {
        MAX_CALIBRATED_ITERATIONS
    } else {
        (DEFAULT_ITERATIONS * TARGET_MILLIS)
            .div_ceil(elapsed_millis)
            .clamp(DEFAULT_ITERATIONS, MAX_CALIBRATED_ITERATIONS)
    };
    Argon2idParams {
        iterations: iterations as u32,
        ..Argon2idParams::DEFAULT
    }
}

pub fn measure_default_cost() -> Result<Duration, VaultError> {
    let password = SecretString::from("mailstore-calibration-password");
    let started = Instant::now();
    derive_password_kek(&password, &[0u8; 16], &Argon2idParams::DEFAULT)?;
    Ok(started.elapsed())
}

pub(crate) fn derive_password_kek(
    password: &SecretString,
    salt: &[u8; 16],
    params: &Argon2idParams,
) -> Result<SecretBox<[u8; KEK_LENGTH]>, VaultError> {
    params.validate()?;
    let normalized = Zeroizing::new(password.expose_secret().nfc().collect::<String>());
    let argon2_params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEK_LENGTH),
    )
    .map_err(|_| VaultError::KeyDerivation)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon2_params);
    let mut kek = Box::new([0u8; KEK_LENGTH]);
    argon2
        .hash_password_into(normalized.as_bytes(), salt, kek.as_mut_slice())
        .map_err(|_| VaultError::KeyDerivation)?;
    Ok(SecretBox::new(kek))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };

    fn kek_bytes(password: &str, salt: &[u8; 16]) -> Result<[u8; 32], VaultError> {
        let kek = derive_password_kek(&SecretString::from(password), salt, &FAST_PARAMS)?;
        Ok(*kek.expose_secret())
    }

    #[test]
    fn password_kek_is_deterministic_for_same_salt() {
        assert_eq!(
            kek_bytes("secret", &[1; 16]).unwrap(),
            kek_bytes("secret", &[1; 16]).unwrap()
        );
    }

    #[test]
    fn password_kek_differs_per_salt() {
        assert_ne!(
            kek_bytes("secret", &[1; 16]).unwrap(),
            kek_bytes("secret", &[2; 16]).unwrap()
        );
    }

    #[test]
    fn nfc_and_nfd_passwords_derive_the_same_kek() {
        assert_eq!(
            kek_bytes("caf\u{e9}", &[3; 16]).unwrap(),
            kek_bytes("cafe\u{301}", &[3; 16]).unwrap()
        );
    }

    #[test]
    fn derive_rejects_out_of_bounds_params_before_hashing() {
        let params = Argon2idParams {
            memory_kib: 19_455,
            ..FAST_PARAMS
        };
        let result = derive_password_kek(&SecretString::from("secret"), &[0; 16], &params);
        assert!(matches!(result, Err(VaultError::KdfParamsOutOfBounds)));
    }
}
