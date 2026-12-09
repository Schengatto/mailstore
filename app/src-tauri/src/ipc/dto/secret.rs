use mailstore_core::{CoreError, InputField, OpenCredential, Protection, require_secret};
use mailstore_vault::{Argon2idParams, RecoveryCode, calibrate, measure_default_cost};
use secrecy::SecretString;

use super::archive::{CredentialInput, ProtectionInput};

const MAX_SECRET_BYTES: usize = 1024;

pub fn secret(field: InputField, text: String) -> Result<SecretString, CoreError> {
    let secret = SecretString::from(text);
    require_secret(field, &secret, MAX_SECRET_BYTES)?;
    Ok(secret)
}

pub fn calibrated_params() -> Result<Argon2idParams, CoreError> {
    Ok(calibrate(measure_default_cost()?))
}

pub enum ParsedCredential {
    None,
    Password(SecretString),
    RecoveryCode(RecoveryCode),
}

impl ParsedCredential {
    pub fn as_open(&self) -> OpenCredential<'_> {
        match self {
            Self::None => OpenCredential::None,
            Self::Password(password) => OpenCredential::Password(password),
            Self::RecoveryCode(code) => OpenCredential::RecoveryCode(code),
        }
    }
}

impl CredentialInput {
    pub fn into_parsed(self) -> Result<ParsedCredential, CoreError> {
        match self {
            Self::None => Ok(ParsedCredential::None),
            Self::Password { password } => {
                secret(InputField::Password, password).map(ParsedCredential::Password)
            }
            Self::RecoveryCode { code } => {
                Ok(ParsedCredential::RecoveryCode(RecoveryCode::parse(&code)?))
            }
        }
    }
}

pub enum ParsedProtection {
    Password(SecretString, Argon2idParams),
    Plaintext,
}

impl ParsedProtection {
    pub fn as_core(&self) -> Protection<'_> {
        match self {
            Self::Password(password, params) => Protection::Password(password, *params),
            Self::Plaintext => Protection::Plaintext,
        }
    }
}

impl ProtectionInput {
    pub fn into_parsed(self) -> Result<ParsedProtection, CoreError> {
        match self {
            Self::Plaintext => Ok(ParsedProtection::Plaintext),
            Self::Password { password } => {
                let password = secret(InputField::Password, password)?;
                Ok(ParsedProtection::Password(password, calibrated_params()?))
            }
        }
    }
}
