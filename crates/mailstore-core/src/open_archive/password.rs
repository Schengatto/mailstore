use mailstore_store::replace_vault_header;
use mailstore_vault::{Argon2idParams, Credential, VaultError, VaultMode};
use secrecy::SecretString;

use super::OpenCredential;
use crate::clock::Clock;
use crate::error::CoreError;
use crate::input::{InputField, require_secret};
use crate::session::VaultSession;

const MAX_PASSWORD_BYTES: usize = 1024;

pub fn change_password<C: Clock>(
    session: &mut VaultSession<C>,
    current: OpenCredential<'_>,
    new_password: &SecretString,
    params: Argon2idParams,
) -> Result<(), CoreError> {
    let archive = session.archive_mut()?;
    require_secret(InputField::Password, new_password, MAX_PASSWORD_BYTES)?;
    if archive.header.mode() == VaultMode::Plaintext {
        return Err(VaultError::NotEncrypted.into());
    }
    let current = match current {
        OpenCredential::None => return Err(CoreError::CredentialRequired),
        OpenCredential::Password(password) => Credential::Password(password),
        OpenCredential::RecoveryCode(code) => Credential::RecoveryCode(code),
    };
    archive.ensure_held()?;
    let mut header = archive.header.clone();
    header.change_password(current, new_password, params)?;
    archive.ensure_held()?;
    replace_vault_header(&archive.root, &header)?;
    archive.header = header;
    Ok(())
}
