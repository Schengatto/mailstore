use mailstore_providers::ProviderCatalog;
use mailstore_store::{AccountId, AccountRecord, Catalog};
use secrecy::ExposeSecret;

use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;

mod draft;
mod input;
mod view;

pub(crate) use draft::{NewAccountDraft, server_endpoint};
pub use input::{AccountInput, AccountUpdate, Security, ServerInput};
pub(crate) use input::{find_provider, require_names};
pub use view::AccountSummary;

pub(crate) fn find_record(
    catalog: &Catalog<'_>,
    id: AccountId,
) -> Result<AccountRecord, CoreError> {
    catalog.account(id)?.ok_or(CoreError::AccountNotFound)
}

pub fn list(access: &ArchiveAccess<'_>) -> Result<Vec<AccountSummary>, CoreError> {
    let records = access.catalog()?.accounts()?;
    Ok(records.into_iter().map(AccountSummary::from).collect())
}

pub fn get(access: &ArchiveAccess<'_>, id: AccountId) -> Result<AccountSummary, CoreError> {
    find_record(&access.catalog()?, id).map(AccountSummary::from)
}

pub fn create(
    access: &ArchiveAccess<'_>,
    providers: &ProviderCatalog,
    input: &AccountInput<'_>,
) -> Result<AccountSummary, CoreError> {
    let draft = input.validate(providers)?;
    access.ensure_writable()?;
    let catalog = access.catalog()?;
    let id = catalog.create_account(&draft.as_new_account(), input.password.expose_secret())?;
    find_record(&catalog, id).map(AccountSummary::from)
}

pub fn update(
    access: &ArchiveAccess<'_>,
    providers: &ProviderCatalog,
    id: AccountId,
    update: &AccountUpdate<'_>,
) -> Result<AccountSummary, CoreError> {
    let catalog = access.catalog()?;
    let current = find_record(&catalog, id)?;
    let server_is_editable = providers
        .by_id(&current.provider_id)
        .is_some_and(|provider| provider.imap.is_none());
    let draft = update.validate(&current, server_is_editable)?;
    access.ensure_writable()?;
    let password = update.password.map(|password| password.expose_secret());
    catalog.update_account_with_credential(id, &draft.as_changes(), password)?;
    find_record(&catalog, id).map(AccountSummary::from)
}

pub fn delete(access: &ArchiveAccess<'_>, id: AccountId) -> Result<(), CoreError> {
    let catalog = access.catalog()?;
    find_record(&catalog, id)?;
    access.ensure_account_idle(id)?;
    access.ensure_writable()?;
    catalog.delete_account(id)?;
    Ok(())
}
