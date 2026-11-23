mod bindings;
mod commands;
mod error;

#[cfg(test)]
mod tests;

pub use bindings::{
    BINDINGS_RELATIVE_PATH, BindingsError, bindings_path, export_bindings, render_bindings,
};
pub use commands::{VaultStatus, vault_status};
pub use error::IpcError;

use tauri::{Runtime, Wry};
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

fn contract_builder<R: Runtime>() -> Builder<R> {
    Builder::<R>::new()
        .commands(collect_commands![commands::vault_status])
        .events(collect_events![])
        .error_handling(ErrorHandlingMode::Result)
}

pub fn bindings_builder() -> Builder<Wry> {
    contract_builder()
}
