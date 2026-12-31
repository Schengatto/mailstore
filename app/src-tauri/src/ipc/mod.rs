mod bindings;
mod commands;
pub mod dto;
mod error;
pub mod paging;

#[cfg(test)]
mod tests;

pub use bindings::{
    BINDINGS_RELATIVE_PATH, BindingsError, bindings_path, export_bindings, render_bindings,
};
pub use commands::vault::vault_status;
pub use dto::VaultStatus;
use dto::{AttachmentHeader, SyncProgressEvent};
pub use error::IpcError;

use tauri::{Runtime, Wry};
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

fn contract_builder<R: Runtime>() -> Builder<R> {
    Builder::<R>::new()
        .commands(collect_commands![
            commands::archive::archive_create,
            commands::archive::archive_open,
            commands::archive::archive_stats,
            commands::archive::archive_integrity,
            commands::archive::archive_vacuum,
            commands::archive::archive_rebuild_fts,
            commands::oauth::accounts_authorize_oauth,
            commands::messages::messages_get_content,
            commands::messages::messages_get_attachment,
            commands::vault::vault_status,
            commands::vault::vault_unlock,
            commands::vault::vault_lock,
            commands::vault::vault_change_password,
            commands::providers::providers_list,
            commands::providers::providers_get,
            commands::providers::providers_resolve,
            commands::accounts::accounts_list,
            commands::accounts::accounts_get,
            commands::accounts::accounts_create,
            commands::accounts::accounts_update,
            commands::accounts::accounts_delete,
            commands::folders::folders_list,
            commands::folders::folders_count_messages,
            commands::folders::folders_rename,
            commands::folders::folders_delete,
            commands::messages::messages_list,
            commands::messages::messages_get,
            commands::messages::messages_delete,
            commands::messages::messages_delete_folder,
            commands::search::search_query,
            commands::settings::settings_get,
            commands::settings::settings_set,
            commands::sync::sync_start,
            commands::sync::sync_cancel,
        ])
        .events(collect_events![SyncProgressEvent])
        .typ::<AttachmentHeader>()
        .error_handling(ErrorHandlingMode::Result)
}

pub fn bindings_builder() -> Builder<Wry> {
    contract_builder()
}
