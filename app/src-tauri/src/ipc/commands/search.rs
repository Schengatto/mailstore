use mailstore_core::{SharedSession, SystemClock, search};
use tauri::State;

use super::runtime::with_archive;
use crate::ipc::IpcError;
use crate::ipc::dto::{MessageSummary, SearchCursor};
use crate::ipc::paging::{Page, PageRequest};

#[tauri::command]
#[specta::specta]
pub async fn search_query(
    session: State<'_, SharedSession<SystemClock>>,
    query: String,
    page: PageRequest<SearchCursor>,
) -> Result<Page<MessageSummary, SearchCursor>, IpcError> {
    let core_page = with_archive(&session, move |access| {
        search::query(access, &query, page.into_core())
    })
    .await?;
    Ok(Page::from_core(core_page))
}
