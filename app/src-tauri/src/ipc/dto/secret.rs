use mailstore_core::{require_secret, CoreError, InputField, OpenCredential, Protection};
use mailstore_vault::{calibrate, measure_default_cost, Argon2idParams, RecoveryCode};
use secrecy::{ExposeSecret, SecretString};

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
                let code = secret(InputField::RecoveryCode, code)?;
                Ok(ParsedCredential::RecoveryCode(RecoveryCode::parse(
                    code.expose_secret(),
                )?))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_recovery_code_yields_invalid_input() {
        let result = CredentialInput::RecoveryCode {
            code: String::new(),
        }
        .into_parsed();

        assert!(matches!(
            result,
            Err(CoreError::InvalidInput(InputField::RecoveryCode))
        ));
    }

    #[test]
    fn valid_recovery_code_parses() {
        let result = CredentialInput::RecoveryCode {
            code: "0123-4567-89AB-CDEF-0123-4567-89AB-CDEF".to_string(),
        }
        .into_parsed();

        assert!(matches!(result, Ok(ParsedCredential::RecoveryCode(_))));
    }
}
