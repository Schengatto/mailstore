#[cfg(test)]
mod support;

use std::time::Duration;

use mailstore_imap::{FailureCode, SyncCancel, SyncOutcome};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, Fault, ListenMode};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, run_sync, run_sync_cancellable};

const MESSAGE_COUNT: u32 = 120;
const CANCEL_AT: usize = 60;

fn inbox_account() -> FakeAccount {
    let inbox = (1..=MESSAGE_COUNT).fold(FakeFolder::new("INBOX", 7), |folder, uid| {
        let raw = format!("Subject: message {uid}\r\n\r\nbody {uid}\r\n");
        folder.with_message(uid, raw.as_bytes())
    });
    FakeAccount::new(USERNAME, PASSWORD).with_folder(inbox)
}

async fn start_server(fault: Option<Fault>) -> FakeImapServer {
    let script = FakeScript::new(ListenMode::ImplicitTls, inbox_account());
    let script = match fault {
        Some(fault) => script.with_fault(fault),
        None => script,
    };
    FakeImapServer::start(script)
        .await
        .expect("fake server starts")
}

fn fetched_uids(server: &FakeImapServer) -> Vec<u32> {
    server
        .commands()
        .into_iter()
        .filter(|command| command.verb == "UID FETCH")
        .filter_map(|command| command.arguments.split_whitespace().next()?.parse().ok())
        .collect()
}

async fn run_cancelled_at_sixty(sink: &mut MemorySink) -> mailstore_imap::SyncReport {
    let server = start_server(None).await;
    let cancel = SyncCancel::default();
    let observer = RecordingObserver::cancelling_at(CANCEL_AT, cancel.clone());
    run_sync_cancellable(&server, sink, &observer, cancel).await
}

#[tokio::test]
async fn cancel_mid_folder_commits_processed_messages() {
    let mut sink = MemorySink::default();

    let report = run_cancelled_at_sixty(&mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Cancelled);
    assert_eq!(report.messages_added, CANCEL_AT);
    assert_eq!(sink.commits.last().map(|cursor| cursor.uid_next), Some(61));
    assert!(sink.completions.is_empty());
    assert!(!sink.synced);
}

#[tokio::test]
async fn next_run_resumes_after_cancel() {
    let mut sink = MemorySink::default();
    run_cancelled_at_sixty(&mut sink).await;
    let server = start_server(None).await;

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(
        fetched_uids(&server),
        (61..=MESSAGE_COUNT).collect::<Vec<_>>()
    );
    assert_eq!(report.messages_added, 60);
}

#[tokio::test]
async fn cancel_during_stalled_fetch_returns_promptly() {
    let server = start_server(Some(Fault::StallOn("UID FETCH"))).await;
    let cancel = SyncCancel::default();
    let canceller = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        canceller.cancel();
    });
    let mut sink = MemorySink::default();
    let observer = RecordingObserver::default();

    let report = tokio::time::timeout(
        Duration::from_secs(5),
        run_sync_cancellable(&server, &mut sink, &observer, cancel),
    )
    .await
    .expect("cancel ends the run before the inactivity timeout");

    assert_eq!(report.outcome, SyncOutcome::Cancelled);
    assert!(
        server
            .commands()
            .iter()
            .all(|command| command.verb != "LOGOUT")
    );
}

#[tokio::test]
async fn cancel_between_commands_logs_out() {
    let server = start_server(None).await;
    let cancel = SyncCancel::default();
    let observer = RecordingObserver::cancelling_at(CANCEL_AT, cancel.clone());

    let report = run_sync_cancellable(&server, &mut MemorySink::default(), &observer, cancel).await;

    assert_eq!(report.outcome, SyncOutcome::Cancelled);
    assert!(
        server
            .commands()
            .iter()
            .any(|command| command.verb == "LOGOUT")
    );
}

#[tokio::test]
async fn failed_commit_after_dropped_command_never_logs_out() {
    let server = start_server(Some(Fault::StallFetchOf(3))).await;
    let cancel = SyncCancel::default();
    let mut sink = MemorySink::failing_commits();
    let observer = RecordingObserver::default();
    let canceller = async {
        while !server
            .commands()
            .iter()
            .any(|command| command.verb == "UID FETCH" && command.arguments.starts_with("3 "))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        cancel.cancel();
    };

    let (report, ()) = tokio::join!(
        async {
            tokio::time::timeout(
                Duration::from_secs(5),
                run_sync_cancellable(&server, &mut sink, &observer, cancel.clone()),
            )
            .await
            .expect("cancel ends the run before the inactivity timeout")
        },
        canceller
    );

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Archive));
    assert_eq!(sink.calls_after_failure, 0);
    assert!(
        server
            .commands()
            .iter()
            .all(|command| command.verb != "LOGOUT")
    );
}

#[tokio::test]
async fn cancel_before_run_touches_nothing() {
    let server = start_server(None).await;
    let cancel = SyncCancel::default();
    cancel.cancel();
    let mut sink = MemorySink::default();

    let report =
        run_sync_cancellable(&server, &mut sink, &RecordingObserver::default(), cancel).await;

    assert_eq!(report.outcome, SyncOutcome::Cancelled);
    assert_eq!(sink.folder_cursor_calls, 0);
    assert_eq!(sink.archive_calls, 0);
    assert!(sink.folders.is_empty());
    assert!(sink.commits.is_empty());
    assert!(sink.completions.is_empty());
    assert!(!sink.synced);
}
