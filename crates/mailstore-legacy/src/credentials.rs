mod enc;
mod json;
mod kdf;

use std::path::Path;

use secrecy::SecretString;
use zeroize::Zeroizing;

use crate::bounded::read_capped;
use crate::error::LegacyError;
use crate::media::{open_source_file, regular_file_exists};

const PLAIN_FILE: &str = "credentials.json";
const ENCRYPTED_FILE: &str = "credentials.enc";
const MAX_CREDENTIALS_BYTES: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct LegacyCredential {
    pub account_id: i64,
    pub username: String,
    pub password: SecretString,
}

pub(crate) fn read_credentials(
    data_dir: &Path,
    password: Option<&SecretString>,
) -> Result<Vec<LegacyCredential>, LegacyError> {
    if let Some(sealed) = load(&data_dir.join(ENCRYPTED_FILE))? {
        let password = password.ok_or(LegacyError::PasswordRequired)?;
        return json::parse_credentials(&enc::decrypt(&sealed, password)?);
    }
    match load(&data_dir.join(PLAIN_FILE))? {
        Some(plain) => json::parse_credentials(&plain),
        None => Ok(Vec::new()),
    }
}

fn load(path: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, LegacyError> {
    if !regular_file_exists(path)? {
        return Ok(None);
    }
    let bytes = read_capped(open_source_file(path)?, MAX_CREDENTIALS_BYTES)?;
    let bytes = bytes.ok_or(LegacyError::CredentialsTooLarge)?;
    Ok(Some(Zeroizing::new(bytes)))
}

#[cfg(test)]
mod tests;
