use mailstore_core::{SharedSession, SystemClock, folders};
use tauri::State;

use super::runtime::with_archive;
use crate::ipc::IpcError;
use crate::ipc::dto::{AccountKey, Folder, FolderKey, MessageCount};

#[tauri::command]
#[specta::specta]
pub async fn folders_list(
    session: State<'_, SharedSession<SystemClock>>,
    account_id: AccountKey,
) -> Result<Vec<Folder>, IpcError> {
    let summaries = with_archive(&session, move |access| {
        folders::list(access, account_id.account_id())
    })
    .await?;
    Ok(summaries.into_iter().map(Folder::from).collect())
}

#[tauri::command]
#[specta::specta]
pub async fn folders_count_messages(
    session: State<'_, SharedSession<SystemClock>>,
    folder_id: FolderKey,
    recursive: bool,
) -> Result<MessageCount, IpcError> {
    let count = with_archive(&session, move |access| {
        folders::count_messages(access, folder_id.folder_id(), recursive)
    })
    .await?;
    Ok(count.into())
}

#[tauri::command]
#[specta::specta]
pub async fn folders_rename(
    session: State<'_, SharedSession<SystemClock>>,
    folder_id: FolderKey,
    display_name: Option<String>,
) -> Result<Folder, IpcError> {
    let summary = with_archive(&session, move |access| {
        folders::rename(access, folder_id.folder_id(), display_name.as_deref())
    })
    .await?;
    Ok(summary.into())
}

#[tauri::command]
#[specta::specta]
pub async fn folders_delete(
    session: State<'_, SharedSession<SystemClock>>,
    folder_id: FolderKey,
) -> Result<MessageCount, IpcError> {
    let removed = with_archive(&session, move |access| {
        folders::delete(access, folder_id.folder_id())
    })
    .await?;
    Ok(removed.into())
}
