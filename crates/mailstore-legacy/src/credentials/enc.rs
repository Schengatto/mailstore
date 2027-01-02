use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use secrecy::{ExposeSecret, SecretString};
use zeroize::Zeroizing;

use crate::error::LegacyError;

use super::kdf::ScryptCost;

const MAGIC: &[u8; 8] = b"MSELCR02";
const SALT_LENGTH: usize = 32;
const COST_LENGTH: usize = 4;
const IV_LENGTH: usize = 12;
const TAG_LENGTH: usize = 16;
const MIN_LENGTH: usize = MAGIC.len() + SALT_LENGTH + 3 * COST_LENGTH + IV_LENGTH + TAG_LENGTH;

struct SealedCredentials<'a> {
    salt: &'a [u8; SALT_LENGTH],
    cost: ScryptCost,
    iv: &'a [u8; IV_LENGTH],
    ciphertext_and_tag: &'a [u8],
}

pub(super) fn decrypt(
    bytes: &[u8],
    password: &SecretString,
) -> Result<Zeroizing<Vec<u8>>, LegacyError> {
    let sealed = parse(bytes)?;
    let password = password.expose_secret().as_bytes();
    let key = sealed.cost.derive_key(password, sealed.salt)?;
    Aes256Gcm::new((&*key).into())
        .decrypt(&Nonce::from(*sealed.iv), sealed.ciphertext_and_tag)
        .map(Zeroizing::new)
        .map_err(|_| LegacyError::WrongPasswordOrCorrupt)
}

fn parse(bytes: &[u8]) -> Result<SealedCredentials<'_>, LegacyError> {
    if bytes.len() < MIN_LENGTH {
        return Err(LegacyError::CredentialsTruncated);
    }
    let rest = bytes
        .strip_prefix(MAGIC.as_slice())
        .ok_or(LegacyError::CredentialsBadMagic)?;
    let (salt, rest) = split(rest)?;
    let (n, rest) = split::<COST_LENGTH>(rest)?;
    let (r, rest) = split::<COST_LENGTH>(rest)?;
    let (p, rest) = split::<COST_LENGTH>(rest)?;
    let (iv, ciphertext_and_tag) = split(rest)?;
    let cost = ScryptCost::new(
        u32::from_le_bytes(*n),
        u32::from_le_bytes(*r),
        u32::from_le_bytes(*p),
    )?;
    Ok(SealedCredentials {
        salt,
        cost,
        iv,
        ciphertext_and_tag,
    })
}

fn split<const LENGTH: usize>(bytes: &[u8]) -> Result<(&[u8; LENGTH], &[u8]), LegacyError> {
    bytes
        .split_first_chunk()
        .ok_or(LegacyError::CredentialsTruncated)
}
