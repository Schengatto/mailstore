use secrecy::SecretString;
use serde::{Deserialize, Serialize};

use crate::archive_id::ArchiveId;
use crate::encoding::{base64_16, base64_24, base64_48};
use crate::error::VaultError;
use crate::kdf::{Argon2idParams, derive_password_kek};
use crate::keys::Dek;
use crate::random::random_bytes;
use crate::recovery::{RecoveryCode, derive_recovery_kek};
use crate::slot_cipher::{SlotContext, unwrap_dek, wrap_dek};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Password,
    Recovery,
}

impl SlotKind {
    pub(crate) fn label(self) -> &'static [u8] {
        match self {
            Self::Password => b"password",
            Self::Recovery => b"recovery",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KeySlot {
    Password {
        argon2id: Argon2idParams,
        #[serde(with = "base64_16")]
        salt: [u8; 16],
        #[serde(with = "base64_24")]
        nonce: [u8; 24],
        #[serde(with = "base64_48")]
        wrapped_dek: [u8; 48],
    },
    Recovery {
        #[serde(with = "base64_16")]
        salt: [u8; 16],
        #[serde(with = "base64_24")]
        nonce: [u8; 24],
        #[serde(with = "base64_48")]
        wrapped_dek: [u8; 48],
    },
}

impl KeySlot {
    pub fn kind(&self) -> SlotKind {
        match self {
            Self::Password { .. } => SlotKind::Password,
            Self::Recovery { .. } => SlotKind::Recovery,
        }
    }
}

pub(crate) fn seal_password_slot(
    dek: &Dek,
    archive_id: &ArchiveId,
    password: &SecretString,
    params: Argon2idParams,
) -> Result<KeySlot, VaultError> {
    let salt = random_bytes::<16>()?;
    let kek = derive_password_kek(password, &salt, &params)?;
    let context = SlotContext {
        kind: SlotKind::Password,
        archive_id,
        salt: &salt,
        params: Some(&params),
    };
    let (nonce, wrapped_dek) = wrap_dek(dek, &kek, &context)?;
    Ok(KeySlot::Password {
        argon2id: params,
        salt,
        nonce,
        wrapped_dek,
    })
}

pub(crate) fn seal_recovery_slot(
    dek: &Dek,
    archive_id: &ArchiveId,
    code: &RecoveryCode,
) -> Result<KeySlot, VaultError> {
    let salt = random_bytes::<16>()?;
    let kek = derive_recovery_kek(code, &salt)?;
    let context = SlotContext {
        kind: SlotKind::Recovery,
        archive_id,
        salt: &salt,
        params: None,
    };
    let (nonce, wrapped_dek) = wrap_dek(dek, &kek, &context)?;
    Ok(KeySlot::Recovery {
        salt,
        nonce,
        wrapped_dek,
    })
}

pub(crate) fn open_password_slot(
    slot: &KeySlot,
    archive_id: &ArchiveId,
    password: &SecretString,
) -> Result<Dek, VaultError> {
    let KeySlot::Password {
        argon2id,
        salt,
        nonce,
        wrapped_dek,
    } = slot
    else {
        return Err(VaultError::InvalidCredentials);
    };
    let kek = derive_password_kek(password, salt, argon2id)?;
    let context = SlotContext {
        kind: SlotKind::Password,
        archive_id,
        salt,
        params: Some(argon2id),
    };
    unwrap_dek(&kek, &context, nonce, wrapped_dek)
}

pub(crate) fn open_recovery_slot(
    slot: &KeySlot,
    archive_id: &ArchiveId,
    code: &RecoveryCode,
) -> Result<Dek, VaultError> {
    let KeySlot::Recovery {
        salt,
        nonce,
        wrapped_dek,
    } = slot
    else {
        return Err(VaultError::InvalidCredentials);
    };
    let kek = derive_recovery_kek(code, salt)?;
    let context = SlotContext {
        kind: SlotKind::Recovery,
        archive_id,
        salt,
        params: None,
    };
    unwrap_dek(&kek, &context, nonce, wrapped_dek)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };

    fn password(text: &str) -> SecretString {
        SecretString::from(text)
    }

    fn sealed_password_slot() -> (Dek, ArchiveId, KeySlot) {
        let dek = Dek::generate().unwrap();
        let archive_id = ArchiveId::generate().unwrap();
        let slot = seal_password_slot(&dek, &archive_id, &password("secret"), FAST_PARAMS).unwrap();
        (dek, archive_id, slot)
    }

    #[test]
    fn password_slot_round_trips_dek() {
        let (dek, archive_id, slot) = sealed_password_slot();
        let opened = open_password_slot(&slot, &archive_id, &password("secret")).unwrap();
        assert_eq!(opened.expose(), dek.expose());
    }

    #[test]
    fn recovery_slot_round_trips_dek() {
        let dek = Dek::generate().unwrap();
        let archive_id = ArchiveId::generate().unwrap();
        let code = RecoveryCode::generate().unwrap();
        let slot = seal_recovery_slot(&dek, &archive_id, &code).unwrap();
        let opened = open_recovery_slot(&slot, &archive_id, &code).unwrap();
        assert_eq!(opened.expose(), dek.expose());
    }

    #[test]
    fn open_with_wrong_password_returns_invalid_credentials() {
        let (_, archive_id, slot) = sealed_password_slot();
        let result = open_password_slot(&slot, &archive_id, &password("other"));
        assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    }

    #[test]
    fn open_with_other_archive_id_returns_invalid_credentials() {
        let (_, _, slot) = sealed_password_slot();
        let other_archive_id = ArchiveId::from_bytes([9; 16]);
        let result = open_password_slot(&slot, &other_archive_id, &password("secret"));
        assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    }

    #[test]
    fn open_with_changed_params_returns_invalid_credentials() {
        let (_, archive_id, mut slot) = sealed_password_slot();
        if let KeySlot::Password { argon2id, .. } = &mut slot {
            argon2id.iterations = 2;
        }
        let result = open_password_slot(&slot, &archive_id, &password("secret"));
        assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    }

    #[test]
    fn open_with_flipped_wrapped_byte_returns_invalid_credentials() {
        let (_, archive_id, mut slot) = sealed_password_slot();
        if let KeySlot::Password { wrapped_dek, .. } = &mut slot {
            wrapped_dek[0] ^= 1;
        }
        let result = open_password_slot(&slot, &archive_id, &password("secret"));
        assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    }

    #[test]
    fn sealing_twice_uses_fresh_salt_and_nonce() {
        let dek = Dek::generate().unwrap();
        let archive_id = ArchiveId::generate().unwrap();
        let code = RecoveryCode::generate().unwrap();
        let first = seal_recovery_slot(&dek, &archive_id, &code).unwrap();
        let second = seal_recovery_slot(&dek, &archive_id, &code).unwrap();
        let (
            KeySlot::Recovery {
                salt: first_salt,
                nonce: first_nonce,
                ..
            },
            KeySlot::Recovery {
                salt: second_salt,
                nonce: second_nonce,
                ..
            },
        ) = (&first, &second)
        else {
            panic!("expected recovery slots");
        };
        assert_ne!(first_salt, second_salt);
        assert_ne!(first_nonce, second_nonce);
    }

    #[test]
    fn opening_a_slot_of_the_other_kind_returns_invalid_credentials() {
        let (_, archive_id, slot) = sealed_password_slot();
        let code = RecoveryCode::generate().unwrap();
        let result = open_recovery_slot(&slot, &archive_id, &code);
        assert!(matches!(result, Err(VaultError::InvalidCredentials)));
    }
}
