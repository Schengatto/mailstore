use mailstore_core::settings;
use mailstore_core::{SharedSession, SystemClock};
use tauri::State;

use super::runtime::with_archive;
use crate::ipc::IpcError;
use crate::ipc::dto::{SettingUpdateInput, SettingsView};

#[tauri::command]
#[specta::specta]
pub async fn settings_get(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<SettingsView, IpcError> {
    with_archive(&session, |access| settings::get(access))
        .await
        .map(SettingsView::from)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_set(
    session: State<'_, SharedSession<SystemClock>>,
    update: SettingUpdateInput,
) -> Result<SettingsView, IpcError> {
    with_archive(&session, move |access| {
        settings::set(access, update.into())
    })
    .await
    .map(SettingsView::from)
}
