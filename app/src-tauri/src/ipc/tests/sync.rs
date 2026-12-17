use std::sync::mpsc::Receiver;
use std::time::Duration;

use mailstore_core::{AccountId, CoreError, ImapFailure, SyncRunOutcome, SyncSummary};
use serde_json::{Value, json};

use super::harness::{Harness, error_of, generic_account_input, unlocked_harness};
use crate::ipc::commands::sync_run::summary_after_run;
use crate::ipc::dto::{SyncProgress, SyncProgressEvent};

fn running_sync_harness() -> (Harness, AccountId) {
    let harness = unlocked_harness();
    let account = AccountId::new(harness.create_account());
    (harness, account)
}

#[test]
fn sync_start_while_locked_is_vault_locked() {
    let (harness, account) = running_sync_harness();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call("sync_start", json!({ "accountId": account.get() }));

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

#[test]
fn sync_start_for_an_unknown_account_is_account_not_found() {
    let harness = unlocked_harness();

    let outcome = harness.call("sync_start", json!({ "accountId": 999 }));

    assert_eq!(outcome, Err(error_of("AccountNotFound")));
}

#[test]
fn sync_cancel_without_a_running_sync_succeeds() {
    let (harness, account) = running_sync_harness();

    let outcome = harness.call("sync_cancel", json!({ "accountId": account.get() }));

    assert_eq!(outcome, Ok(Value::Null));
}

#[test]
fn sync_cancel_while_locked_is_vault_locked() {
    let (harness, account) = running_sync_harness();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call("sync_cancel", json!({ "accountId": account.get() }));

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

#[test]
fn sync_start_while_a_sync_holds_the_account_is_rejected() {
    let (harness, account) = running_sync_harness();
    let session = harness.session();
    let _lease = session.lock().unwrap().begin_sync(account).unwrap();

    let outcome = harness.call("sync_start", json!({ "accountId": account.get() }));

    assert_eq!(outcome, Err(error_of("SyncAlreadyRunning")));
}

fn refused_connection_account(harness: &Harness) -> i64 {
    let mut input = generic_account_input();
    input["server"] = json!({ "host": "127.0.0.1", "port": 1, "security": "tls" });
    let account = harness
        .call("accounts_create", json!({ "input": input }))
        .unwrap();
    account["id"].as_i64().unwrap()
}

fn events_until_finished(receiver: &Receiver<SyncProgressEvent>) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let event = receiver.recv_timeout(Duration::from_secs(60)).unwrap();
        let finished = matches!(event.progress, SyncProgress::Finished { .. });
        seen.push(serde_json::to_value(&event).unwrap());
        if finished {
            return seen;
        }
    }
}

#[test]
fn a_run_ends_with_finished_after_the_lease_is_released() {
    let (harness, events) = Harness::recording_sync_events();
    harness.create_plaintext_archive();
    let account = refused_connection_account(&harness);

    let started = harness.call("sync_start", json!({ "accountId": account }));
    let seen = events_until_finished(&events);
    let restarted = harness.call("sync_start", json!({ "accountId": account }));
    events_until_finished(&events);

    assert_eq!(started, Ok(Value::Null));
    assert_eq!(seen[0]["progress"], json!({ "kind": "Connecting" }));
    assert_eq!(seen[0]["accountId"], json!(account));
    let finished = &seen[seen.len() - 1]["progress"];
    assert_eq!(finished["kind"], "Finished");
    assert_eq!(
        finished["outcome"],
        json!({ "kind": "Failed", "error": { "code": "ImapConnectionFailed" } })
    );
    assert_eq!(restarted, Ok(Value::Null));
}

#[test]
fn a_failed_run_releases_its_lease_and_reports_an_internal_failure() {
    let (harness, account) = running_sync_harness();
    let session = harness.session();
    let lease_id = {
        let mut guard = session.lock().unwrap();
        let lease = guard.begin_sync(account).unwrap();
        assert!(matches!(
            guard.begin_sync(account),
            Err(CoreError::SyncAlreadyRunning)
        ));
        lease.id()
    };

    let summary = summary_after_run::<()>(Err(()), &session, lease_id);

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Failed(CoreError::Imap(ImapFailure::Internal))
    ));
    assert!(session.lock().unwrap().begin_sync(account).is_ok());
}

#[test]
fn a_finished_run_keeps_its_summary_untouched() {
    let (harness, account) = running_sync_harness();
    let session = harness.session();
    let lease = session.lock().unwrap().begin_sync(account).unwrap();
    let finished = SyncSummary::from_error(CoreError::ReauthorizationRequired);

    let summary = summary_after_run::<()>(Ok(finished), &session, lease.id());

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Failed(CoreError::ReauthorizationRequired)
    ));
    assert!(matches!(
        session.lock().unwrap().begin_sync(account),
        Err(CoreError::SyncAlreadyRunning)
    ));
}
