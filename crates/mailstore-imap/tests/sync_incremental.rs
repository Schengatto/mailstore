#[cfg(test)]
mod support;

use mailstore_imap::{SyncOutcome, SyncReport};
use mailstore_imap_fake::{
    FakeAccount, FakeFolder, FakeImapServer, FakeScript, Fault, ListenMode, read_only_violations,
};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, run_sync};

const SERVER_UID_VALIDITY: u32 = 7;

fn numbered_message(number: u32) -> Vec<u8> {
    format!("Subject: message {number}\r\n\r\nbody {number}\r\n").into_bytes()
}

fn account_with_uids(uids: &[u32], uid_validity: u32) -> FakeAccount {
    let inbox = uids
        .iter()
        .fold(FakeFolder::new("INBOX", uid_validity), |folder, uid| {
            folder.with_message(*uid, &numbered_message(*uid))
        });
    FakeAccount::new(USERNAME, PASSWORD).with_folder(inbox)
}

async fn run_against(
    account: FakeAccount,
    fault: Option<Fault>,
    sink: &mut MemorySink,
) -> (SyncReport, FakeImapServer) {
    let script = FakeScript::new(ListenMode::ImplicitTls, account);
    let script = match fault {
        Some(fault) => script.with_fault(fault),
        None => script,
    };
    let server = FakeImapServer::start(script)
        .await
        .expect("fake server starts");
    let report = run_sync(&server, sink, &RecordingObserver::default()).await;
    (report, server)
}

fn arguments_of(server: &FakeImapServer, verb: &str) -> Vec<String> {
    server
        .commands()
        .into_iter()
        .filter(|command| command.verb == verb)
        .map(|command| command.arguments)
        .collect()
}

fn fetched_uids(server: &FakeImapServer) -> Vec<u32> {
    arguments_of(server, "UID FETCH")
        .iter()
        .filter_map(|arguments| arguments.split_whitespace().next()?.parse().ok())
        .collect()
}

#[tokio::test]
async fn second_run_fetches_only_new_uids() {
    let mut sink = MemorySink::default();
    run_against(
        account_with_uids(&[1, 2, 3], SERVER_UID_VALIDITY),
        None,
        &mut sink,
    )
    .await;

    let (report, server) = run_against(
        account_with_uids(&[1, 2, 3, 4, 5], SERVER_UID_VALIDITY),
        None,
        &mut sink,
    )
    .await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(fetched_uids(&server), [4, 5]);
    assert_eq!(report.messages_added, 2);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(6)
    );
    assert!(read_only_violations(&server.commands()).is_empty());
}

#[tokio::test]
async fn second_run_without_new_mail_sends_no_fetch() {
    let mut sink = MemorySink::default();
    let account = account_with_uids(&[1, 2, 3], SERVER_UID_VALIDITY);
    run_against(account.clone(), None, &mut sink).await;

    let (report, server) = run_against(account, None, &mut sink).await;

    assert_eq!(report.messages_added, 0);
    assert_eq!(report.folders_completed, 1);
    assert!(arguments_of(&server, "UID FETCH").is_empty());
    assert!(arguments_of(&server, "UID SEARCH").is_empty());
}

#[tokio::test]
async fn uid_validity_change_restarts_from_one() {
    let mut sink = MemorySink::default();
    run_against(
        account_with_uids(&[1, 2, 3], SERVER_UID_VALIDITY),
        None,
        &mut sink,
    )
    .await;

    let (report, server) = run_against(account_with_uids(&[1, 2, 3], 8), None, &mut sink).await;

    assert_eq!(fetched_uids(&server), [1, 2, 3]);
    assert_eq!(report.messages_added, 0);
    let cursor = sink.cursor_of("INBOX").expect("INBOX has a cursor");
    assert_eq!(cursor.uid_validity, 8);
    assert_eq!(cursor.uid_next, 4);
}

#[tokio::test]
async fn search_is_chunked() {
    let mut sink = MemorySink::default();

    let (report, server) = run_against(
        account_with_uids(&[1, 6000, 12000], SERVER_UID_VALIDITY),
        None,
        &mut sink,
    )
    .await;

    assert_eq!(
        arguments_of(&server, "UID SEARCH"),
        ["UID 1:5000", "UID 5001:10000", "UID 10001:12000"]
    );
    assert_eq!(report.messages_added, 3);
    assert_eq!(fetched_uids(&server), [1, 6000, 12000]);
}

#[tokio::test]
async fn missing_uid_next_falls_back_to_open_search() {
    let mut sink = MemorySink::default();
    run_against(
        account_with_uids(&[1, 2], SERVER_UID_VALIDITY),
        Some(Fault::OmitUidNext),
        &mut sink,
    )
    .await;

    let (report, server) = run_against(
        account_with_uids(&[1, 2, 3], SERVER_UID_VALIDITY),
        Some(Fault::OmitUidNext),
        &mut sink,
    )
    .await;

    assert_eq!(arguments_of(&server, "UID SEARCH"), ["UID 3:*"]);
    assert_eq!(fetched_uids(&server), [3]);
    assert_eq!(report.messages_added, 1);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(4)
    );
}

#[tokio::test]
async fn open_search_above_highest_uid_fetches_nothing() {
    let mut sink = MemorySink::default();
    let account = account_with_uids(&[1, 2], SERVER_UID_VALIDITY);
    run_against(account.clone(), Some(Fault::OmitUidNext), &mut sink).await;

    let (report, server) = run_against(account, Some(Fault::OmitUidNext), &mut sink).await;

    assert!(fetched_uids(&server).is_empty());
    assert_eq!(report.messages_added, 0);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(3)
    );
}
