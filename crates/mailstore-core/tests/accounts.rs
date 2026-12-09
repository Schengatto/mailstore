#[cfg(test)]
mod support;

use std::path::Path;

use mailstore_core::accounts::{
    self, AccountInput, AccountSummary, AccountUpdate, Security, ServerInput,
};
use mailstore_core::{AccountId, CoreError, InputField, Protection, VaultSession, maintenance};
use mailstore_providers::{AuthMethod, ProviderCatalog};
use rusqlite::Connection;
use secrecy::SecretString;
use support::archive::{FakeClock, installed_session, sync_inbox};
use tempfile::TempDir;

const MAIL_HOST: &str = "mail.example.test";

struct Fixture {
    root: TempDir,
    _scratch: TempDir,
    session: VaultSession<FakeClock>,
    providers: ProviderCatalog,
}

#[cfg(test)]
fn fixture() -> Fixture {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    Fixture {
        root,
        _scratch: scratch,
        session,
        providers: ProviderCatalog::embedded().unwrap(),
    }
}

#[cfg(test)]
fn password() -> SecretString {
    SecretString::from("app password")
}

#[cfg(test)]
fn server(security: Security) -> ServerInput<'static> {
    ServerInput {
        host: MAIL_HOST,
        port: 993,
        security,
    }
}

#[cfg(test)]
fn generic_input<'a>(
    password: &'a SecretString,
    server: Option<ServerInput<'a>>,
) -> AccountInput<'a> {
    AccountInput {
        provider_id: "generic",
        display_name: "Work",
        username: "user@example.test",
        password,
        server,
    }
}

#[cfg(test)]
fn create_generic(fixture: &mut Fixture, security: Security) -> AccountSummary {
    let password = password();
    let input = generic_input(&password, Some(server(security)));
    let access = fixture.session.archive().unwrap();
    accounts::create(&access, &fixture.providers, &input).unwrap()
}

#[cfg(test)]
fn stored_row(root: &Path, id: AccountId, column: &str) -> i64 {
    Connection::open(root.join(mailstore_store::CATALOG_FILE))
        .unwrap()
        .query_row(
            &format!("SELECT {column} FROM accounts WHERE id = ?1"),
            [id.get()],
            |row| row.get(0),
        )
        .unwrap()
}

#[cfg(test)]
fn stored_password(root: &Path, id: AccountId) -> String {
    Connection::open(root.join(mailstore_store::CATALOG_FILE))
        .unwrap()
        .query_row(
            "SELECT password FROM credentials WHERE account_id = ?1",
            [id.get()],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn account_survives_a_create_get_update_delete_round_trip() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();

    assert_eq!(accounts::get(&access, created.id).unwrap(), created);
    assert_eq!(
        accounts::list(&access).unwrap(),
        std::slice::from_ref(&created)
    );
    assert_eq!(
        stored_password(fixture.root.path(), created.id),
        "app password"
    );

    let new_password = SecretString::from("rotated");
    let changed = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &AccountUpdate {
            display_name: "  Home ",
            username: "other@example.test",
            password: Some(&new_password),
            server: Some(ServerInput {
                host: "imap.example.test",
                port: 143,
                security: Security::StartTls,
            }),
        },
    )
    .unwrap();

    assert_rotated_account(&changed);
    assert_eq!(stored_password(fixture.root.path(), created.id), "rotated");
    accounts::delete(&access, created.id).unwrap();
    assert!(accounts::list(&access).unwrap().is_empty());
}

#[cfg(test)]
fn assert_rotated_account(changed: &AccountSummary) {
    assert_eq!(changed.display_name, "Home");
    assert_eq!(changed.username, "other@example.test");
    assert_eq!(changed.host, "imap.example.test");
    assert_eq!(changed.port, 143);
    assert_eq!(changed.security, Security::StartTls);
}

#[test]
fn start_tls_is_stored_as_use_tls_zero_and_read_back() {
    let mut fixture = fixture();

    let created = create_generic(&mut fixture, Security::StartTls);

    assert_eq!(created.security, Security::StartTls);
    assert_eq!(stored_row(fixture.root.path(), created.id, "use_tls"), 0);
    let access = fixture.session.archive().unwrap();
    assert_eq!(
        accounts::get(&access, created.id).unwrap().security,
        Security::StartTls
    );
}

#[test]
fn catalog_provider_takes_its_endpoint_from_the_catalog() {
    let mut fixture = fixture();
    let password = password();
    let input = AccountInput {
        provider_id: "gmail",
        ..generic_input(&password, None)
    };
    let access = fixture.session.archive().unwrap();

    let created = accounts::create(&access, &fixture.providers, &input).unwrap();

    let imap = fixture
        .providers
        .by_id("gmail")
        .unwrap()
        .imap
        .clone()
        .unwrap();
    assert_eq!(created.host, imap.host);
    assert_eq!(created.port, imap.port.get());
    assert_eq!(created.provider_id, "gmail");
}

#[test]
fn update_without_a_server_keeps_the_stored_endpoint() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::StartTls);
    let access = fixture.session.archive().unwrap();

    let changed = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &AccountUpdate {
            display_name: "Renamed",
            username: &created.username,
            password: None,
            server: None,
        },
    )
    .unwrap();

    assert_eq!(changed.display_name, "Renamed");
    assert_eq!(
        (changed.host, changed.port, changed.security),
        (created.host, created.port, created.security)
    );
    assert_eq!(
        stored_password(fixture.root.path(), created.id),
        "app password"
    );
}

#[cfg(test)]
fn update_server<'a>(
    password: Option<&'a SecretString>,
    server: ServerInput<'a>,
) -> AccountUpdate<'a> {
    AccountUpdate {
        display_name: "Work",
        username: "user@example.test",
        password,
        server: Some(server),
    }
}

#[test]
fn endpoint_change_without_a_new_password_is_rejected() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();
    let changed_endpoints = [
        ServerInput {
            host: "attacker.example.test",
            ..server(Security::Tls)
        },
        ServerInput {
            port: 994,
            ..server(Security::Tls)
        },
        server(Security::StartTls),
    ];

    for endpoint in changed_endpoints {
        let update = update_server(None, endpoint);
        let outcome = accounts::update(&access, &fixture.providers, created.id, &update);

        assert!(matches!(
            outcome,
            Err(CoreError::InvalidInput(InputField::Password))
        ));
    }
    assert_eq!(accounts::get(&access, created.id).unwrap(), created);
}

#[test]
fn endpoint_change_with_a_new_password_is_applied() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();
    let new_password = SecretString::from("for the new host");
    let new_server = ServerInput {
        host: "imap.example.test",
        ..server(Security::Tls)
    };

    let changed = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &update_server(Some(&new_password), new_server),
    )
    .unwrap();

    assert_eq!(changed.host, "imap.example.test");
    assert_eq!(
        stored_password(fixture.root.path(), created.id),
        "for the new host"
    );
}

#[test]
fn unchanged_endpoint_without_a_password_keeps_the_stored_password() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();

    let changed = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &update_server(None, server(Security::Tls)),
    )
    .unwrap();

    assert_eq!(changed.host, MAIL_HOST);
    assert_eq!(
        stored_password(fixture.root.path(), created.id),
        "app password"
    );
}

#[test]
fn server_edits_are_rejected_for_catalog_providers() {
    let mut fixture = fixture();
    let password = password();
    let input = AccountInput {
        provider_id: "gmail",
        ..generic_input(&password, None)
    };
    let access = fixture.session.archive().unwrap();
    let created = accounts::create(&access, &fixture.providers, &input).unwrap();

    let outcome = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &AccountUpdate {
            display_name: "Work",
            username: "user@example.test",
            password: None,
            server: Some(server(Security::Tls)),
        },
    );

    assert!(matches!(
        outcome,
        Err(CoreError::InvalidInput(InputField::Server))
    ));
    assert_eq!(accounts::get(&access, created.id).unwrap(), created);
}

#[test]
fn invalid_update_leaves_the_account_unchanged() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();

    let outcome = accounts::update(
        &access,
        &fixture.providers,
        created.id,
        &AccountUpdate {
            display_name: "Renamed",
            username: "   ",
            password: None,
            server: None,
        },
    );

    assert!(matches!(
        outcome,
        Err(CoreError::InvalidInput(InputField::Username))
    ));
    assert_eq!(accounts::get(&access, created.id).unwrap(), created);
}

#[test]
fn missing_account_is_reported_by_get_update_and_delete() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let missing = AccountId::new(404);
    let update = AccountUpdate {
        display_name: "Work",
        username: "user@example.test",
        password: None,
        server: None,
    };

    assert!(matches!(
        accounts::get(&access, missing),
        Err(CoreError::AccountNotFound)
    ));
    assert!(matches!(
        accounts::update(&access, &fixture.providers, missing, &update),
        Err(CoreError::AccountNotFound)
    ));
    assert!(matches!(
        accounts::delete(&access, missing),
        Err(CoreError::AccountNotFound)
    ));
}

#[test]
fn oauth2_only_provider_is_rejected_with_auth_method() {
    let mut fixture = fixture();
    let password = password();
    let input = AccountInput {
        provider_id: "outlook",
        ..generic_input(&password, None)
    };
    let access = fixture.session.archive().unwrap();

    let outcome = accounts::create(&access, &fixture.providers, &input);

    let outlook = fixture.providers.by_id("outlook").unwrap();
    assert_eq!(outlook.auth_methods, [AuthMethod::OAuth2]);
    assert!(matches!(
        outcome,
        Err(CoreError::InvalidInput(InputField::AuthMethod))
    ));
}

#[tokio::test]
async fn deleting_an_account_keeps_its_archived_messages() {
    let mut fixture = fixture();
    let created = create_generic(&mut fixture, Security::Tls);
    let access = fixture.session.archive().unwrap();
    sync_inbox(&access, created.id, 1..=3).await;
    let before = maintenance::stats(&access).unwrap();

    accounts::delete(&access, created.id).unwrap();

    let after = maintenance::stats(&access).unwrap();
    assert_eq!((before.messages, before.placements), (3, 3));
    assert_eq!(
        (after.accounts, after.messages, after.placements),
        (0, 3, 0)
    );
    assert_eq!(after.blob_bytes, before.blob_bytes);
}
