use mailstore_core::{SharedSession, SystemClock, content, messages};
use tauri::State;

use super::runtime::with_archive;
use crate::ipc::IpcError;
use crate::ipc::dto::{
    AttachmentPayload, FolderKey, MessageContentView, MessageCount, MessageCursor, MessageDetail,
    MessageKey, MessageSummary,
};
use crate::ipc::paging::{Page, PageRequest};

#[tauri::command]
#[specta::specta]
pub async fn messages_list(
    session: State<'_, SharedSession<SystemClock>>,
    folder_id: FolderKey,
    page: PageRequest<MessageCursor>,
) -> Result<Page<MessageSummary, MessageCursor>, IpcError> {
    let core_page = with_archive(&session, move |access| {
        messages::list(access, folder_id.folder_id(), page.into_core())
    })
    .await?;
    Ok(Page::from_core(core_page))
}

#[tauri::command]
#[specta::specta]
pub async fn messages_get(
    session: State<'_, SharedSession<SystemClock>>,
    message_id: MessageKey,
) -> Result<MessageDetail, IpcError> {
    let detail = with_archive(&session, move |access| {
        messages::get(access, message_id.message_id())
    })
    .await?;
    Ok(detail.into())
}

#[tauri::command]
#[specta::specta]
pub async fn messages_get_content(
    session: State<'_, SharedSession<SystemClock>>,
    message_id: MessageKey,
) -> Result<MessageContentView, IpcError> {
    let raw = with_archive(&session, move |access| {
        content::read_message(access, message_id.message_id())
    })
    .await?;
    let view = content::message_content(raw).await?;
    Ok(view.into())
}

#[tauri::command]
#[specta::specta]
pub async fn messages_get_attachment(
    session: State<'_, SharedSession<SystemClock>>,
    message_id: MessageKey,
    index: u32,
) -> Result<AttachmentPayload, IpcError> {
    let raw = with_archive(&session, move |access| {
        content::read_message(access, message_id.message_id())
    })
    .await?;
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    let attachment = content::message_attachment(raw, index).await?;
    Ok(attachment.into())
}

#[tauri::command]
#[specta::specta]
pub async fn messages_delete(
    session: State<'_, SharedSession<SystemClock>>,
    message_id: MessageKey,
) -> Result<(), IpcError> {
    with_archive(&session, move |access| {
        messages::delete(access, message_id.message_id())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn messages_delete_folder(
    session: State<'_, SharedSession<SystemClock>>,
    folder_id: FolderKey,
) -> Result<MessageCount, IpcError> {
    let removed = with_archive(&session, move |access| {
        messages::purge_folder(access, folder_id.folder_id())
    })
    .await?;
    Ok(removed.into())
}
