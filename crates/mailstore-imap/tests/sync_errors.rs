#[cfg(test)]
mod support;

use std::time::Duration;

use mailstore_imap::{
    FailureCode, FolderFailure, FolderFailureCode, SkipReason, SkippedMessage, SyncEvent,
    SyncOutcome, SyncReport, Timeouts,
};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, Fault, ListenMode};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, password, run_sync, run_sync_configured};

fn folder_with_uids(name: &str, uids: &[u32]) -> FakeFolder {
    uids.iter().fold(FakeFolder::new(name, 7), |folder, uid| {
        folder.with_message(
            *uid,
            format!("Subject: {uid}\r\n\r\nbody {uid}\r\n").as_bytes(),
        )
    })
}

fn account_of(folders: Vec<FakeFolder>) -> FakeAccount {
    folders.into_iter().fold(
        FakeAccount::new(USERNAME, PASSWORD),
        FakeAccount::with_folder,
    )
}

async fn start_server(account: FakeAccount, fault: Option<Fault>) -> FakeImapServer {
    let script = FakeScript::new(ListenMode::ImplicitTls, account);
    let script = match fault {
        Some(fault) => script.with_fault(fault),
        None => script,
    };
    FakeImapServer::start(script)
        .await
        .expect("fake server starts")
}

async fn run_inbox_with(
    fault: Option<Fault>,
    sink: &mut MemorySink,
    observer: &RecordingObserver,
) -> (SyncReport, FakeImapServer) {
    let account = account_of(vec![folder_with_uids("INBOX", &[1, 2, 3, 4])]);
    let server = start_server(account, fault).await;
    let report = run_sync(&server, sink, observer).await;
    (report, server)
}

fn fetched_uids(server: &FakeImapServer) -> Vec<u32> {
    server
        .commands()
        .into_iter()
        .filter(|command| command.verb == "UID FETCH")
        .filter_map(|command| command.arguments.split_whitespace().next()?.parse().ok())
        .collect()
}

fn inbox_skip(uid: u32, reason: SkipReason) -> SkippedMessage {
    SkippedMessage {
        path: "INBOX".to_owned(),
        uid,
        reason,
    }
}

#[tokio::test]
async fn missing_body_skips_and_holds_watermark() {
    let mut sink = MemorySink::default();
    let observer = RecordingObserver::default();

    let (report, _) = run_inbox_with(Some(Fault::EmptyBodyFor(2)), &mut sink, &observer).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 3);
    assert_eq!(report.folders_completed, 1);
    assert_eq!(
        report.skipped_messages,
        [inbox_skip(2, SkipReason::MissingBody)]
    );
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(2)
    );
    let last_progress = observer
        .events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            SyncEvent::MessageProgress { done, total, .. } => Some((done, total)),
            _ => None,
        });
    assert_eq!(last_progress, Some((4, 4)));
}

#[tokio::test]
async fn next_run_retries_skipped_uid() {
    let mut sink = MemorySink::default();
    run_inbox_with(
        Some(Fault::EmptyBodyFor(2)),
        &mut sink,
        &RecordingObserver::default(),
    )
    .await;

    let (report, server) = run_inbox_with(None, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(fetched_uids(&server), [2, 3, 4]);
    assert_eq!(report.messages_added, 1);
    assert!(report.skipped_messages.is_empty());
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(5)
    );
}

#[tokio::test]
async fn rejected_fetch_skips_message() {
    let mut sink = MemorySink::default();

    let (report, _) = run_inbox_with(
        Some(Fault::RejectFetchOf(3)),
        &mut sink,
        &RecordingObserver::default(),
    )
    .await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 3);
    let skipped: Vec<u32> = report
        .skipped_messages
        .iter()
        .map(|skipped| skipped.uid)
        .collect();
    assert_eq!(skipped, [3]);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(3)
    );
}

#[tokio::test]
async fn rejected_examine_fails_folder_only() {
    let account = account_of(vec![
        folder_with_uids("INBOX", &[1]),
        folder_with_uids("Sent", &[1]),
    ]);
    let server = start_server(account, Some(Fault::RejectExamineOf("INBOX"))).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(
        report.folders_failed,
        [FolderFailure {
            path: "INBOX".to_owned(),
            code: FolderFailureCode::Rejected
        }]
    );
    assert_eq!(report.folders_completed, 1);
    assert!(
        sink.cursor_of("Sent")
            .is_some_and(|cursor| cursor.uid_next == 2)
    );
    assert!(sink.synced);
}

#[tokio::test]
async fn connection_loss_ends_run() {
    let account = account_of(vec![
        folder_with_uids("First", &[1, 2]),
        folder_with_uids("Second", &[1]),
        folder_with_uids("Third", &[1]),
    ]);
    let server = start_server(account, Some(Fault::StallExamineOf("Second"))).await;
    let mut sink = MemorySink::default();
    let timeouts = Timeouts {
        inactivity: Duration::from_secs(1),
        ..Timeouts::default()
    };

    let report = run_sync_configured(
        &server,
        &mut sink,
        &RecordingObserver::default(),
        timeouts,
        &password(USERNAME, PASSWORD),
    )
    .await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Timeout));
    assert_eq!(sink.completions.len(), 1);
    assert_eq!(
        sink.cursor_of("First").map(|cursor| cursor.uid_next),
        Some(3)
    );
    assert!(
        server
            .commands()
            .iter()
            .all(|command| command.arguments != "\"Third\"")
    );
    assert!(!sink.synced);
}

#[tokio::test]
async fn authentication_failure_writes_nothing() {
    let account = account_of(vec![folder_with_uids("INBOX", &[1])]);
    let server = start_server(account, None).await;
    let mut sink = MemorySink::default();

    let report = run_sync_configured(
        &server,
        &mut sink,
        &RecordingObserver::default(),
        Timeouts::default(),
        &password(USERNAME, "wrong"),
    )
    .await;

    assert_eq!(
        report.outcome,
        SyncOutcome::Failed(FailureCode::Authentication)
    );
    assert_eq!(sink.folder_cursor_calls, 0);
    assert_eq!(sink.archive_calls, 0);
    assert!(sink.folders.is_empty());
    assert!(sink.commits.is_empty());
    assert!(sink.completions.is_empty());
    assert!(!sink.synced);
}

fn inbox_and_sent() -> FakeAccount {
    account_of(vec![
        folder_with_uids("INBOX", &[1, 2, 3, 4]),
        folder_with_uids("Sent", &[9]),
    ])
}

async fn sync_inbox_and_sent(fault: Option<Fault>, sink: &mut MemorySink) -> SyncReport {
    let server = start_server(inbox_and_sent(), fault).await;
    run_sync(&server, sink, &RecordingObserver::default()).await
}

fn inbox_mark(sink: &MemorySink) -> Option<u32> {
    sink.cursor_of("INBOX").map(|cursor| cursor.uid_next)
}

#[tokio::test]
async fn rejected_search_fails_the_folder_without_moving_its_mark() {
    let mut sink = MemorySink::default();

    let report = sync_inbox_and_sent(Some(Fault::RejectSearchOf("INBOX")), &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(
        report.folders_failed,
        [FolderFailure {
            path: "INBOX".to_owned(),
            code: FolderFailureCode::Rejected
        }]
    );
    assert_eq!(report.messages_added, 1);
    assert_eq!(inbox_mark(&sink), Some(1));
    let retried = sync_inbox_and_sent(None, &mut sink).await;
    assert_eq!(retried.messages_added, 4);
    assert_eq!(inbox_mark(&sink), Some(5));
}

#[tokio::test]
async fn search_cut_off_by_bye_ends_the_run_without_moving_the_mark() {
    let mut sink = MemorySink::default();

    let report = sync_inbox_and_sent(Some(Fault::CloseDuringSearchOf("INBOX")), &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Connection));
    assert_eq!(inbox_mark(&sink), Some(1));
    assert!(sink.completions.is_empty());
    assert!(!sink.synced);
    let retried = sync_inbox_and_sent(None, &mut sink).await;
    assert_eq!(retried.outcome, SyncOutcome::Completed);
    assert_eq!(retried.messages_added, 5);
    assert_eq!(inbox_mark(&sink), Some(5));
}

#[tokio::test]
async fn rejected_list_fails_the_run_without_stamping_the_account() {
    let mut sink = MemorySink::default();

    let report = sync_inbox_and_sent(Some(Fault::RejectList), &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Protocol));
    assert_eq!(sink.folder_cursor_calls, 0);
    assert!(!sink.synced);
}

#[tokio::test]
async fn examine_cut_off_by_bye_ends_the_run() {
    let mut sink = MemorySink::default();

    let report = sync_inbox_and_sent(Some(Fault::CloseDuringExamineOf("INBOX")), &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Connection));
    assert!(report.folders_failed.is_empty());
    assert_eq!(sink.folder_cursor_calls, 1);
    assert!(!sink.synced);
}
