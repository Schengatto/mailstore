use std::ffi::{OsStr, OsString};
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
    FolderName,
    Query,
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
    RootSource::Picked(path).resolve()
}

#[derive(Debug, Clone, Copy)]
pub enum RootSource<'a> {
    Picked(&'a Path),
    Resolved(&'a Path),
}

impl<'a> RootSource<'a> {
    pub fn resolve(self) -> Result<PathBuf, CoreError> {
        self.require_input_rules()?;
        Ok(without_verbatim_prefix(canonical_archive_root(
            self.path(),
        )?))
    }

    fn require_input_rules(self) -> Result<(), CoreError> {
        match self {
            Self::Picked(path) => require_archive_root_path(path),
            Self::Resolved(_) => Ok(()),
        }
    }

    fn path(self) -> &'a Path {
        match self {
            Self::Picked(path) | Self::Resolved(path) => path,
        }
    }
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

fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let plain_prefix = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => OsString::from(format!("{}:", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => unc_prefix(server, share),
        _ => return path,
    };
    let mut plain = PathBuf::from(plain_prefix);
    plain.extend(components);
    plain
}

fn unc_prefix(server: &OsStr, share: &OsStr) -> OsString {
    let mut prefix = OsString::from(r"\\");
    prefix.push(server);
    prefix.push(r"\");
    prefix.push(share);
    prefix
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn verbatim_disk_path_becomes_a_plain_drive_path() {
        let resolved = without_verbatim_prefix(PathBuf::from(r"\\?\C:\Mail\Archive"));

        assert_eq!(resolved, PathBuf::from(r"C:\Mail\Archive"));
    }

    #[test]
    fn verbatim_unc_path_becomes_a_plain_unc_path() {
        let resolved = without_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\Mail"));

        assert_eq!(resolved, PathBuf::from(r"\\server\share\Mail"));
    }

    #[test]
    fn a_unc_root_skips_the_input_rules_only_once_resolved() {
        let unc_root = Path::new(r"\\srv\sh\mail");

        assert!(RootSource::Resolved(unc_root).require_input_rules().is_ok());
        assert!(matches!(
            RootSource::Picked(unc_root).require_input_rules(),
            Err(CoreError::InvalidInput(InputField::Root))
        ));
        assert!(matches!(
            RootSource::Picked(unc_root).resolve(),
            Err(CoreError::InvalidInput(InputField::Root))
        ));
    }

    #[test]
    fn plain_paths_are_left_unchanged() {
        for plain in [r"C:\Mail", r"\\server\share\Mail"] {
            assert_eq!(
                without_verbatim_prefix(PathBuf::from(plain)),
                PathBuf::from(plain)
            );
        }
    }
}
