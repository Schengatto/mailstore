use mailstore_core::settings::{SettingUpdate, Settings, Theme};
use serde::{Deserialize, Serialize};
use specta::Type;

use super::Nullable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ThemeView {
    Light,
    Dark,
}

impl From<Theme> for ThemeView {
    fn from(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self::Light,
            Theme::Dark => Self::Dark,
        }
    }
}

impl From<ThemeView> for Theme {
    fn from(theme: ThemeView) -> Self {
        match theme {
            ThemeView::Light => Self::Light,
            ThemeView::Dark => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub theme: Nullable<ThemeView>,
}

impl From<Settings> for SettingsView {
    fn from(settings: Settings) -> Self {
        Self {
            theme: settings.theme.map(ThemeView::from),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
pub enum SettingUpdateInput {
    Theme(ThemeView),
}

impl From<SettingUpdateInput> for SettingUpdate {
    fn from(update: SettingUpdateInput) -> Self {
        match update {
            SettingUpdateInput::Theme(theme) => Self::Theme(theme.into()),
        }
    }
}
