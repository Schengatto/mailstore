use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;

const THEME_KEY: &str = "theme";
const LIGHT_VALUE: &str = "light";
const DARK_VALUE: &str = "dark";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    fn stored_value(self) -> &'static str {
        match self {
            Self::Light => LIGHT_VALUE,
            Self::Dark => DARK_VALUE,
        }
    }

    fn from_stored_value(value: &str) -> Option<Self> {
        match value {
            LIGHT_VALUE => Some(Self::Light),
            DARK_VALUE => Some(Self::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme: Option<Theme>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingUpdate {
    Theme(Theme),
}

pub fn get(access: &ArchiveAccess<'_>) -> Result<Settings, CoreError> {
    let stored = access.catalog()?.get_setting(THEME_KEY)?;
    Ok(Settings {
        theme: stored.as_deref().and_then(Theme::from_stored_value),
    })
}

pub fn set(access: &ArchiveAccess<'_>, update: SettingUpdate) -> Result<Settings, CoreError> {
    access.ensure_writable()?;
    let SettingUpdate::Theme(theme) = update;
    access
        .catalog()?
        .put_setting(THEME_KEY, theme.stored_value())?;
    Ok(Settings { theme: Some(theme) })
}
