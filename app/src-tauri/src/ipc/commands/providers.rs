use std::sync::Arc;

use mailstore_core::{CoreError, InputField, require_text};
use mailstore_providers::{Provider, ProviderCatalog};
use tauri::State;

use crate::ipc::IpcError;

const MAX_PROVIDER_ID_BYTES: usize = 64;
const MAX_EMAIL_BYTES: usize = 320;

#[tauri::command]
#[specta::specta]
pub fn providers_list(catalog: State<'_, Arc<ProviderCatalog>>) -> Vec<Provider> {
    catalog.providers().to_vec()
}

#[tauri::command]
#[specta::specta]
pub fn providers_get(
    catalog: State<'_, Arc<ProviderCatalog>>,
    id: String,
) -> Result<Option<Provider>, IpcError> {
    let id = require_text(InputField::ProviderId, &id, MAX_PROVIDER_ID_BYTES)?;
    Ok(catalog.by_id(id).cloned())
}

#[tauri::command]
#[specta::specta]
pub fn providers_resolve(
    catalog: State<'_, Arc<ProviderCatalog>>,
    email: String,
) -> Result<Option<Provider>, IpcError> {
    let address = require_text(InputField::Email, &email, MAX_EMAIL_BYTES)?;
    if !address.contains('@') {
        return Err(CoreError::InvalidInput(InputField::Email).into());
    }
    Ok(catalog.resolve_email(address).cloned())
}
