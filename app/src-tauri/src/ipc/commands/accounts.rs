use std::sync::Arc;

use mailstore_core::accounts::{self, AccountInput, AccountSummary, AccountUpdate};
use mailstore_core::{ArchiveAccess, CoreError, InputField, SharedSession, SystemClock};
use mailstore_providers::ProviderCatalog;
use tauri::State;

use super::runtime::with_archive;
use crate::ipc::IpcError;
use crate::ipc::dto::{Account, AccountCreateInput, AccountKey, AccountUpdateInput, secret};

fn create_account(
    access: &ArchiveAccess<'_>,
    providers: &ProviderCatalog,
    input: AccountCreateInput,
) -> Result<AccountSummary, CoreError> {
    let password = secret(InputField::Password, input.password)?;
    let core_input = AccountInput {
        provider_id: &input.provider_id,
        display_name: &input.display_name,
        username: &input.username,
        password: &password,
        server: input.server.as_ref().map(|server| server.as_core()),
    };
    accounts::create(access, providers, &core_input)
}

fn update_account(
    access: &ArchiveAccess<'_>,
    providers: &ProviderCatalog,
    key: &AccountKey,
    input: AccountUpdateInput,
) -> Result<AccountSummary, CoreError> {
    let password = input
        .password
        .map(|text| secret(InputField::Password, text))
        .transpose()?;
    let core_update = AccountUpdate {
        display_name: &input.display_name,
        username: &input.username,
        password: password.as_ref(),
        server: input.server.as_ref().map(|server| server.as_core()),
    };
    accounts::update(access, providers, key.account_id(), &core_update)
}

#[tauri::command]
#[specta::specta]
pub async fn accounts_list(
    session: State<'_, SharedSession<SystemClock>>,
) -> Result<Vec<Account>, IpcError> {
    let summaries = with_archive(&session, |access| accounts::list(access)).await?;
    Ok(summaries.into_iter().map(Account::from).collect())
}

#[tauri::command]
#[specta::specta]
pub async fn accounts_get(
    session: State<'_, SharedSession<SystemClock>>,
    id: AccountKey,
) -> Result<Account, IpcError> {
    with_archive(&session, move |access| accounts::get(access, id.account_id()))
        .await
        .map(Account::from)
}

#[tauri::command]
#[specta::specta]
pub async fn accounts_create(
    session: State<'_, SharedSession<SystemClock>>,
    catalog: State<'_, Arc<ProviderCatalog>>,
    input: AccountCreateInput,
) -> Result<Account, IpcError> {
    let providers = Arc::clone(&catalog);
    with_archive(&session, move |access| {
        create_account(access, &providers, input)
    })
    .await
    .map(Account::from)
}

#[tauri::command]
#[specta::specta]
pub async fn accounts_update(
    session: State<'_, SharedSession<SystemClock>>,
    catalog: State<'_, Arc<ProviderCatalog>>,
    id: AccountKey,
    input: AccountUpdateInput,
) -> Result<Account, IpcError> {
    let providers = Arc::clone(&catalog);
    with_archive(&session, move |access| {
        update_account(access, &providers, &id, input)
    })
    .await
    .map(Account::from)
}

#[tauri::command]
#[specta::specta]
pub async fn accounts_delete(
    session: State<'_, SharedSession<SystemClock>>,
    id: AccountKey,
) -> Result<(), IpcError> {
    with_archive(&session, move |access| {
        accounts::delete(access, id.account_id())
    })
    .await
}
