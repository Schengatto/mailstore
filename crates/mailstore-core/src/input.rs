use std::path::{Component, Path, PathBuf, Prefix};

use mailstore_store::canonical_archive_root;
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

pub fn require_text(field: InputField, text: &str, max_bytes: usize) -> Result<&str, CoreError> {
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
    let acceptable = path.is_absolute()
        && path.as_os_str().len() <= MAX_ROOT_PATH_BYTES
        && !path.to_string_lossy().chars().any(char::is_control)
        && path.components().all(is_local_component);
    if acceptable {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(InputField::Root))
    }
}

pub fn resolve_archive_root(path: &Path) -> Result<PathBuf, CoreError> {
    require_archive_root_path(path)?;
    let resolved = without_verbatim_disk_prefix(canonical_archive_root(path)?);
    require_archive_root_path(&resolved)?;
    Ok(resolved)
}

fn is_local_component(component: Component<'_>) -> bool {
    match component {
        Component::Prefix(prefix) => matches!(prefix.kind(), Prefix::Disk(_)),
        Component::Normal(segment) => {
            let segment = segment.to_string_lossy();
            !segment.ends_with('.') && !segment.ends_with(' ')
        }
        Component::RootDir | Component::CurDir | Component::ParentDir => true,
    }
}

fn without_verbatim_disk_prefix(path: PathBuf) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let Prefix::VerbatimDisk(drive) = prefix.kind() else {
        return path;
    };
    let mut plain = PathBuf::from(format!("{}:", char::from(drive)));
    plain.extend(components);
    plain
}
