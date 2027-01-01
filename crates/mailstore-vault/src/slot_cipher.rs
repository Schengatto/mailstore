use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use secrecy::{ExposeSecret, SecretBox};
use zeroize::Zeroizing;

use crate::archive_id::ArchiveId;
use crate::error::VaultError;
use crate::kdf::Argon2idParams;
use crate::keys::Dek;
use crate::random::random_bytes;
use crate::slot::SlotKind;

const AAD_PREFIX: &[u8] = b"mailstore-vault/v1/";

pub(crate) struct SlotContext<'a> {
    pub(crate) kind: SlotKind,
    pub(crate) archive_id: &'a ArchiveId,
    pub(crate) salt: &'a [u8; 16],
    pub(crate) params: Option<&'a Argon2idParams>,
}

impl SlotContext<'_> {
    pub(crate) fn associated_data(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(64);
        data.extend_from_slice(AAD_PREFIX);
        data.extend_from_slice(self.kind.label());
        data.push(0x00);
        data.extend_from_slice(self.archive_id.as_bytes());
        data.extend_from_slice(self.salt);
        if let Some(params) = self.params {
            data.extend_from_slice(&params.memory_kib.to_le_bytes());
            data.extend_from_slice(&params.iterations.to_le_bytes());
            data.extend_from_slice(&params.parallelism.to_le_bytes());
        }
        data
    }
}

pub(crate) fn wrap_dek(
    dek: &Dek,
    kek: &SecretBox<[u8; 32]>,
    context: &SlotContext,
) -> Result<([u8; 24], [u8; 48]), VaultError> {
    let nonce = random_bytes::<24>()?;
    let cipher = XChaCha20Poly1305::new_from_slice(kek.expose_secret())
        .map_err(|_| VaultError::KeyDerivation)?;
    let aad = context.associated_data();
    let payload = Payload {
        msg: dek.expose(),
        aad: &aad,
    };
    let wrapped = cipher
        .encrypt(&XNonce::from(nonce), payload)
        .map_err(|_| VaultError::EncryptionFailed)?;
    let wrapped_dek = <[u8; 48]>::try_from(wrapped).map_err(|_| VaultError::EncryptionFailed)?;
    Ok((nonce, wrapped_dek))
}

pub(crate) fn unwrap_dek(
    kek: &SecretBox<[u8; 32]>,
    context: &SlotContext,
    nonce: &[u8; 24],
    wrapped_dek: &[u8; 48],
) -> Result<Dek, VaultError> {
    let cipher = XChaCha20Poly1305::new_from_slice(kek.expose_secret())
        .map_err(|_| VaultError::KeyDerivation)?;
    let aad = context.associated_data();
    let payload = Payload {
        msg: wrapped_dek,
        aad: &aad,
    };
    let plain = Zeroizing::new(
        cipher
            .decrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| VaultError::InvalidCredentials)?,
    );
    Dek::init_with(|key| {
        if plain.len() != key.len() {
            return Err(VaultError::InvalidCredentials);
        }
        key.copy_from_slice(&plain);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associated_data_follows_the_documented_layout() {
        let archive_id = ArchiveId::from_bytes([1; 16]);
        let context = SlotContext {
            kind: SlotKind::Password,
            archive_id: &archive_id,
            salt: &[2; 16],
            params: Some(&Argon2idParams::DEFAULT),
        };
        let mut expected = b"mailstore-vault/v1/password\0".to_vec();
        expected.extend_from_slice(&[1; 16]);
        expected.extend_from_slice(&[2; 16]);
        expected.extend_from_slice(&65_536u32.to_le_bytes());
        expected.extend_from_slice(&3u32.to_le_bytes());
        expected.extend_from_slice(&1u32.to_le_bytes());
        assert_eq!(context.associated_data(), expected);
    }
}
