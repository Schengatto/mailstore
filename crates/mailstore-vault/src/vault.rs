use secrecy::{ExposeSecret, SecretString};

use crate::archive_id::ArchiveId;
use crate::error::VaultError;
use crate::header::{VaultHeader, VaultMode};
use crate::kdf::Argon2idParams;
use crate::keys::Dek;
use crate::recovery::RecoveryCode;
use crate::slot::{open_password_slot, open_recovery_slot, seal_password_slot, seal_recovery_slot};

pub enum Credential<'a> {
    Password(&'a SecretString),
    RecoveryCode(&'a RecoveryCode),
}

pub struct CreatedVault {
    pub header: VaultHeader,
    pub dek: Dek,
    pub recovery_code: RecoveryCode,
}

fn reject_empty_password(password: &SecretString) -> Result<(), VaultError> {
    if password.expose_secret().is_empty() {
        Err(VaultError::EmptyPassword)
    } else {
        Ok(())
    }
}

pub fn create_encrypted_vault(
    password: &SecretString,
    params: Argon2idParams,
) -> Result<CreatedVault, VaultError> {
    reject_empty_password(password)?;
    params.validate()?;
    let archive_id = ArchiveId::generate()?;
    let dek = Dek::generate()?;
    let recovery_code = RecoveryCode::generate()?;
    let password_slot = seal_password_slot(&dek, &archive_id, password, params)?;
    let recovery_slot = seal_recovery_slot(&dek, &archive_id, &recovery_code)?;
    let header = VaultHeader::new(
        archive_id,
        VaultMode::Encrypted,
        vec![password_slot, recovery_slot],
    );
    Ok(CreatedVault {
        header,
        dek,
        recovery_code,
    })
}

pub fn create_plaintext_vault() -> Result<VaultHeader, VaultError> {
    Ok(VaultHeader::new(
        ArchiveId::generate()?,
        VaultMode::Plaintext,
        Vec::new(),
    ))
}

impl VaultHeader {
    pub fn unlock(&self, credential: Credential<'_>) -> Result<Dek, VaultError> {
        self.require_encrypted()?;
        match credential {
            Credential::Password(password) => {
                let slot = self.password_slot().ok_or(VaultError::InvalidCredentials)?;
                open_password_slot(slot, self.archive_id(), password)
            }
            Credential::RecoveryCode(code) => {
                let slot = self.recovery_slot().ok_or(VaultError::InvalidCredentials)?;
                open_recovery_slot(slot, self.archive_id(), code)
            }
        }
    }

    pub fn change_password(
        &mut self,
        current: Credential<'_>,
        new_password: &SecretString,
        params: Argon2idParams,
    ) -> Result<(), VaultError> {
        self.require_encrypted()?;
        reject_empty_password(new_password)?;
        params.validate()?;
        let dek = self.unlock(current)?;
        let slot = seal_password_slot(&dek, self.archive_id(), new_password, params)?;
        self.replace_password_slot(slot);
        Ok(())
    }

    fn require_encrypted(&self) -> Result<(), VaultError> {
        match self.mode() {
            VaultMode::Encrypted => Ok(()),
            VaultMode::Plaintext => Err(VaultError::NotEncrypted),
        }
    }
}
