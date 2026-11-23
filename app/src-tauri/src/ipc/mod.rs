mod commands;
mod error;

#[cfg(test)]
mod tests;

pub use commands::{VaultStatus, vault_status};
pub use error::IpcError;

use tauri::{Runtime, Wry};
use tauri_specta::{Builder, collect_commands, collect_events};

fn contract_builder<R: Runtime>() -> Builder<R> {
    Builder::<R>::new()
        .commands(collect_commands![commands::vault_status])
        .events(collect_events![])
}

pub fn bindings_builder() -> Builder<Wry> {
    contract_builder()
}
