use std::sync::Arc;

use mailstore_core::{OAuthLogin, authorize_oauth};
use tauri::State;

use super::runtime::Session;
use crate::ipc::IpcError;
use crate::ipc::dto::{Account, OAuthAuthorizeInput};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn accounts_authorize_oauth(
    session: State<'_, Session>,
    state: State<'_, AppState>,
    request: OAuthAuthorizeInput,
) -> Result<Account, IpcError> {
    let platform = Arc::clone(&state.platform);
    let open_url = move |url: &str| platform.open_authorization_url(url);
    let login = OAuthLogin {
        session: &session,
        providers: &state.providers,
        remote: &state.remote,
        open_url: &open_url,
    };
    let account = authorize_oauth(login, request.into()).await?;
    Ok(Account::from(account))
}
