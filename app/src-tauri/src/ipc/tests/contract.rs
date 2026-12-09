use mailstore_core::LockOwner;
use mailstore_store::{ArchiveLock, DeviceId, SystemWallClock};
use serde_json::{Value, json};

use super::harness::Harness;
use crate::ipc::render_bindings;

const COMMAND_NAMES: [&str; 19] = [
    "archiveCreate",
    "archiveOpen",
    "archiveStats",
    "archiveIntegrity",
    "archiveVacuum",
    "vaultStatus",
    "vaultUnlock",
    "vaultLock",
    "vaultChangePassword",
    "providersList",
    "providersGet",
    "providersResolve",
    "accountsList",
    "accountsGet",
    "accountsCreate",
    "accountsUpdate",
    "accountsDelete",
    "settingsGet",
    "settingsSet",
];

fn generic_account_input() -> Value {
    json!({
        "providerId": "generic",
        "displayName": "Work",
        "username": "me@example.test",
        "password": "app-secret",
        "server": { "host": "imap.example.test", "port": 993, "security": "tls" },
    })
}

fn none_credential() -> Value {
    json!({ "kind": "none" })
}

#[test]
fn plaintext_archive_serves_accounts_settings_and_stats_until_locked() {
    let harness = Harness::new();
    harness.create_plaintext_archive();

    let account = harness
        .call(
            "accounts_create",
            json!({ "input": generic_account_input() }),
        )
        .unwrap();
    assert_eq!(account["providerId"], "generic");
    assert_eq!(account["security"], "tls");
    assert!(!account.to_string().contains("app-secret"));
    let listed = harness.call("accounts_list", json!({})).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    let updated = harness.call(
        "settings_set",
        json!({ "update": { "key": "theme", "value": "dark" } }),
    );
    assert_eq!(updated, Ok(json!({ "theme": "dark" })));
    assert_eq!(
        harness.call("settings_get", json!({})),
        Ok(json!({ "theme": "dark" }))
    );
    let stats = harness.call("archive_stats", json!({})).unwrap();
    assert_eq!(stats["accounts"], 1);

    let locked = harness.call("vault_lock", json!({}));
    assert_eq!(
        locked,
        Ok(json!({ "locked": true, "archive": { "encrypted": false } }))
    );
    assert_vault_locked(&harness, "accounts_list");
    assert_vault_locked(&harness, "archive_stats");
}

fn assert_vault_locked(harness: &Harness, command: &str) {
    assert_eq!(
        harness.call(command, json!({})),
        Err(json!({ "code": "VaultLocked" }))
    );
}

#[test]
fn locked_vault_unlocks_again_and_reopens_the_same_archive() {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    harness.call("vault_lock", json!({})).unwrap();

    let unlocked = harness.call("vault_unlock", json!({ "credential": none_credential() }));

    assert_eq!(
        unlocked,
        Ok(json!({ "locked": false, "archive": { "encrypted": false } }))
    );
    assert_eq!(harness.call("accounts_list", json!({})), Ok(json!([])));
    let reopened = harness.call(
        "archive_open",
        json!({
            "root": harness.root_path(),
            "credential": none_credential(),
            "confirmTakeover": false,
        }),
    );
    assert_eq!(reopened.unwrap()["locked"], false);
}

#[test]
fn unlock_without_a_remembered_archive_reports_no_archive_open() {
    let harness = Harness::new();

    assert_eq!(
        harness.call("vault_unlock", json!({ "credential": none_credential() })),
        Err(json!({ "code": "NoArchiveOpen" }))
    );
}

#[test]
fn providers_work_while_locked_and_resolve_rejects_oversized_input() {
    let harness = Harness::new();

    let providers = harness.call("providers_list", json!({})).unwrap();
    assert!(!providers.as_array().unwrap().is_empty());
    assert_eq!(
        harness.call("providers_resolve", json!({ "email": "a".repeat(321) })),
        Err(json!({ "code": "InvalidInput", "field": "Email" }))
    );
    assert_eq!(
        harness.call("providers_resolve", json!({ "email": "no-at-sign" })),
        Err(json!({ "code": "InvalidInput", "field": "Email" }))
    );
    assert_eq!(
        harness.call("providers_get", json!({ "id": "x".repeat(65) })),
        Err(json!({ "code": "InvalidInput", "field": "ProviderId" }))
    );
}

#[test]
fn empty_secrets_are_rejected_before_any_work() {
    let harness = Harness::new();
    let empty_password = json!({ "kind": "password", "password": "" });

    assert_eq!(
        harness.call(
            "archive_create",
            json!({ "root": harness.root_path(), "protection": empty_password }),
        ),
        Err(json!({ "code": "InvalidInput", "field": "Password" }))
    );
    assert_eq!(
        harness.call(
            "vault_change_password",
            json!({ "current": none_credential(), "newPassword": "" }),
        ),
        Err(json!({ "code": "InvalidInput", "field": "Password" }))
    );
    assert_eq!(
        harness.call("vault_unlock", json!({ "credential": empty_password })),
        Err(json!({ "code": "InvalidInput", "field": "Password" }))
    );
}

#[test]
fn confirmed_takeover_without_a_noted_holder_is_invalid_input() {
    let harness = Harness::new();

    let attempt = harness.call(
        "archive_open",
        json!({
            "root": harness.root_path(),
            "credential": none_credential(),
            "confirmTakeover": true,
        }),
    );

    assert_eq!(
        attempt,
        Err(json!({ "code": "InvalidInput", "field": "Takeover" }))
    );
}

#[test]
fn archive_in_use_notes_the_holder_and_binds_the_takeover_to_that_root() {
    let harness = Harness::new();
    let other_owner = LockOwner::new(DeviceId::generate().unwrap(), 4242);
    let _held = ArchiveLock::acquire(harness.root.path(), other_owner, SystemWallClock).unwrap();
    let open = |root: String, confirm: bool| {
        harness.call(
            "archive_open",
            json!({ "root": root, "credential": none_credential(), "confirmTakeover": confirm }),
        )
    };

    let in_use = open(harness.root_path(), false).unwrap_err();
    assert_eq!(in_use["code"], "ArchiveInUse");
    assert_eq!(in_use["holder"]["readable"], true);

    let confirmed = open(harness.root_path(), true).unwrap_err();
    assert_ne!(confirmed["code"], "InvalidInput");
    let other_root = tempfile::TempDir::new().unwrap();
    let elsewhere = open(other_root.path().to_str().unwrap().to_owned(), true);
    assert_eq!(
        elsewhere,
        Err(json!({ "code": "InvalidInput", "field": "Takeover" }))
    );
}

#[test]
fn rendered_bindings_contain_every_command_and_no_bigint() {
    let rendered = render_bindings().unwrap();

    for name in COMMAND_NAMES {
        assert!(rendered.contains(name), "missing command {name}");
    }
    assert!(!rendered.to_lowercase().contains("bigint"));
}
