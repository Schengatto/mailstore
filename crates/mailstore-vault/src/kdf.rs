use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::VaultError;
use crate::nfc_text::nfc_normalized;
use crate::secret_bytes::init_secret_bytes;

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
        let within_bounds = (19_456..=262_144).contains(&self.memory_kib)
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
    let normalized = nfc_normalized(password.expose_secret());
    let argon2 = build_argon2(params)?;
    let mut work_area = allocate_work_area(argon2.params().block_count())?;
    init_secret_bytes(|kek| {
        hash_into_kek(
            &argon2,
            &HashInput {
                password: normalized.as_bytes(),
                salt,
            },
            kek,
            &mut work_area,
        )
    })
}

fn build_argon2(params: &Argon2idParams) -> Result<Argon2<'static>, VaultError> {
    let argon2_params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEK_LENGTH),
    )
    .map_err(|_| VaultError::KeyDerivation)?;
    Ok(Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        argon2_params,
    ))
}

fn allocate_work_area(block_count: usize) -> Result<Zeroizing<Vec<Block>>, VaultError> {
    let mut blocks = Zeroizing::new(Vec::new());
    blocks
        .try_reserve_exact(block_count)
        .map_err(|_| VaultError::KeyDerivation)?;
    blocks.resize(block_count, Block::new());
    Ok(blocks)
}

struct HashInput<'a> {
    password: &'a [u8],
    salt: &'a [u8],
}

fn hash_into_kek(
    argon2: &Argon2<'_>,
    input: &HashInput<'_>,
    kek: &mut [u8; KEK_LENGTH],
    work_area: &mut [Block],
) -> Result<(), VaultError> {
    let outcome =
        argon2.hash_password_into_with_memory(input.password, input.salt, kek, &mut *work_area);
    work_area.iter_mut().for_each(Zeroize::zeroize);
    outcome.map_err(|_| VaultError::KeyDerivation)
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

    fn dirty_work_area(block_count: usize) -> Vec<Block> {
        let mut block = Block::new();
        block.as_mut().fill(u64::MAX);
        vec![block; block_count]
    }

    fn is_wiped(work_area: &[Block]) -> bool {
        work_area
            .iter()
            .all(|block| block.as_ref().iter().all(|word| *word == 0))
    }

    #[test]
    fn work_area_is_wiped_after_a_successful_derivation() {
        let argon2 = build_argon2(&FAST_PARAMS).unwrap();
        let mut work_area = dirty_work_area(argon2.params().block_count());
        let mut kek = [0u8; KEK_LENGTH];
        hash_into_kek(
            &argon2,
            &HashInput {
                password: b"secret",
                salt: &[1; 16],
            },
            &mut kek,
            &mut work_area,
        )
        .unwrap();
        assert!(is_wiped(&work_area));
        assert_ne!(kek, [0u8; KEK_LENGTH]);
    }

    #[test]
    fn work_area_is_wiped_after_a_failed_derivation() {
        let argon2 = build_argon2(&FAST_PARAMS).unwrap();
        let mut work_area = dirty_work_area(argon2.params().block_count());
        let mut kek = [0u8; KEK_LENGTH];
        let result = hash_into_kek(
            &argon2,
            &HashInput {
                password: b"secret",
                salt: &[1; 4],
            },
            &mut kek,
            &mut work_area,
        );
        assert!(matches!(result, Err(VaultError::KeyDerivation)));
        assert!(is_wiped(&work_area));
    }

    #[test]
    fn caller_provided_work_area_gives_the_same_key_as_the_allocating_call() {
        let argon2 = build_argon2(&FAST_PARAMS).unwrap();
        let mut work_area = dirty_work_area(argon2.params().block_count());
        let mut with_area = [0u8; KEK_LENGTH];
        hash_into_kek(
            &argon2,
            &HashInput {
                password: b"secret",
                salt: &[3; 16],
            },
            &mut with_area,
            &mut work_area,
        )
        .unwrap();
        let mut allocating = [0u8; KEK_LENGTH];
        argon2
            .hash_password_into(b"secret", &[3; 16], &mut allocating)
            .unwrap();
        assert_eq!(with_area, allocating);
    }

    #[test]
    fn allocated_work_area_matches_the_block_count() {
        let work_area = allocate_work_area(8).unwrap();
        assert_eq!(work_area.len(), 8);
        assert!(is_wiped(&work_area));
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
