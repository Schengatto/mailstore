use std::path::Path;

use secrecy::{ExposeSecret, SecretString};

use crate::error::CoreError;

pub const MAX_ROOT_PATH_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputField {
    Root,
    Credential,
    Password,
    RecoveryCode,
    Email,
    ProviderId,
    DisplayName,
    Username,
    Server,
    Host,
    Port,
    AuthMethod,
    SettingValue,
    Takeover,
    PageLimit,
    Cursor,
}

pub fn require_text(
    field: InputField,
    text: &str,
    max_bytes: usize,
) -> Result<&str, CoreError> {
    let trimmed = text.trim();
    let acceptable =
        !trimmed.is_empty() && trimmed.len() <= max_bytes && !trimmed.chars().any(char::is_control);
    if acceptable {
        Ok(trimmed)
    } else {
        Err(CoreError::InvalidInput(field))
    }
}

pub fn require_secret(
    field: InputField,
    secret: &SecretString,
    max_bytes: usize,
) -> Result<(), CoreError> {
    let length = secret.expose_secret().len();
    if length == 0 || length > max_bytes {
        return Err(CoreError::InvalidInput(field));
    }
    Ok(())
}

pub fn require_archive_root_path(path: &Path) -> Result<(), CoreError> {
    if path.is_absolute() && path.as_os_str().len() <= MAX_ROOT_PATH_BYTES {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(InputField::Root))
    }
}
