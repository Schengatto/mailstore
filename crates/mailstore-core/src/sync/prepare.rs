use std::num::NonZeroU16;

use mailstore_imap::{ServerEndpoint, TlsMode};
use mailstore_store::{AccountId, AccountRecord};
use secrecy::SecretString;

use super::lease::SyncLease;
use crate::accounts::find_record;
use crate::clock::Clock;
use crate::error::CoreError;
use crate::input::InputField;
use crate::session::VaultSession;

pub struct SyncAccount {
    pub endpoint: ServerEndpoint,
    pub username: String,
    pub password: Option<SecretString>,
    pub provider_id: String,
}

pub struct PreparedSync {
    pub lease: SyncLease,
    pub account: SyncAccount,
}

pub fn prepare_sync<C: Clock>(
    session: &mut VaultSession<C>,
    account: AccountId,
) -> Result<PreparedSync, CoreError> {
    let sync_account = read_sync_account(session, account)?;
    let lease = session.begin_sync(account)?;
    Ok(PreparedSync {
        lease,
        account: sync_account,
    })
}

pub fn cancel_sync<C: Clock>(
    session: &mut VaultSession<C>,
    account: AccountId,
) -> Result<(), CoreError> {
    session.cancel_sync(account)
}

fn read_sync_account<C: Clock>(
    session: &mut VaultSession<C>,
    account: AccountId,
) -> Result<SyncAccount, CoreError> {
    let access = session.archive()?;
    let catalog = access.catalog()?;
    let record = find_record(&catalog, account)?;
    let password = catalog.credential(account)?;
    sync_account_from(record, password)
}

fn sync_account_from(
    record: AccountRecord,
    password: Option<SecretString>,
) -> Result<SyncAccount, CoreError> {
    let port = NonZeroU16::new(record.port).ok_or(CoreError::InvalidInput(InputField::Port))?;
    let tls_mode = if record.use_tls {
        TlsMode::Tls
    } else {
        TlsMode::StartTls
    };
    Ok(SyncAccount {
        endpoint: ServerEndpoint {
            host: record.host,
            port,
            tls_mode,
        },
        username: record.username,
        password,
        provider_id: record.provider_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(port: u16, use_tls: bool) -> AccountRecord {
        AccountRecord {
            id: AccountId::new(1),
            provider_id: "generic".to_owned(),
            display_name: "Work".to_owned(),
            kind: "imap".to_owned(),
            host: "imap.example.test".to_owned(),
            port,
            use_tls,
            username: "archiver".to_owned(),
            last_sync_at: None,
        }
    }

    #[test]
    fn use_tls_means_implicit_tls() {
        let account = sync_account_from(record(993, true), None).unwrap();

        assert_eq!(account.endpoint.tls_mode, TlsMode::Tls);
        assert_eq!(account.endpoint.port.get(), 993);
        assert_eq!(account.endpoint.host, "imap.example.test");
        assert_eq!(account.username, "archiver");
        assert_eq!(account.provider_id, "generic");
    }

    #[test]
    fn plain_port_means_starttls() {
        let account = sync_account_from(record(143, false), None).unwrap();

        assert_eq!(account.endpoint.tls_mode, TlsMode::StartTls);
    }

    #[test]
    fn zero_port_is_invalid_input() {
        let outcome = sync_account_from(record(0, true), None);

        assert!(matches!(
            outcome,
            Err(CoreError::InvalidInput(InputField::Port))
        ));
    }
}
