#[cfg(test)]
mod support;

use mailstore_imap::{
    FailureCode, MAX_SEARCHES_PER_WINDOW, SyncCancel, SyncEngine, SyncEvent, SyncOutcome,
    SyncReport, SyncRequest, Timeouts, TlsMode,
};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, Fault};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, password, run_sync, settings_for, start_faulty_server};

fn message(uid: u32) -> Vec<u8> {
    format!("Subject: message {uid}\r\n\r\nbody {uid}\r\n").into_bytes()
}

fn inbox_with(uids: &[u32]) -> FakeFolder {
    uids.iter()
        .fold(FakeFolder::new("INBOX", 7), |folder, uid| {
            folder.with_message(*uid, &message(*uid))
        })
}

fn account_with(folder: FakeFolder) -> FakeAccount {
    FakeAccount::new(USERNAME, PASSWORD).with_folder(folder)
}

async fn run_windowed(
    server: &FakeImapServer,
    sink: &mut MemorySink,
    observer: &RecordingObserver,
    uid_window: usize,
) -> SyncReport {
    let settings = settings_for(server, TlsMode::Tls, Timeouts::default());
    let credentials = password(USERNAME, PASSWORD);
    let request = SyncRequest {
        settings: &settings,
        credentials: &credentials,
    };
    SyncEngine::new(request, sink, observer, SyncCancel::default())
        .with_uid_window(uid_window)
        .run()
        .await
}

fn searches(server: &FakeImapServer) -> Vec<String> {
    server
        .commands()
        .into_iter()
        .filter(|command| command.verb == "UID SEARCH")
        .map(|command| command.arguments)
        .collect()
}

fn fetch_count(server: &FakeImapServer) -> usize {
    server
        .commands()
        .iter()
        .filter(|command| command.verb == "UID FETCH")
        .count()
}

fn last_progress(observer: &RecordingObserver) -> Option<(usize, usize)> {
    observer
        .events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            SyncEvent::MessageProgress { done, total, .. } => Some((done, total)),
            _ => None,
        })
}

#[tokio::test]
async fn endless_untagged_search_ends_the_run_with_a_protocol_failure() {
    let account = account_with(inbox_with(&[1, 2, 3]));
    let server = start_faulty_server(account, Some(Fault::EndlessSearchOf("INBOX"))).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Protocol));
    assert!(sink.messages.is_empty());
    assert!(sink.commits.is_empty());
    assert_eq!(fetch_count(&server), 0);
}

#[tokio::test]
async fn endless_list_ends_the_run_with_a_protocol_failure() {
    let account = account_with(inbox_with(&[1]));
    let server = start_faulty_server(account, Some(Fault::EndlessList)).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Protocol));
    assert!(sink.folders.is_empty());
    assert!(searches(&server).is_empty());
}

#[tokio::test]
async fn endless_untagged_fetch_ends_the_run_with_a_protocol_failure() {
    let account = account_with(inbox_with(&[1, 2, 3]));
    let server = start_faulty_server(account, Some(Fault::EndlessFetchOf(2))).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Protocol));
    assert!(report.skipped_messages.is_empty());
    assert_eq!(fetch_count(&server), 2);
}

#[tokio::test]
async fn maximal_uidnext_runs_a_bounded_number_of_searches() {
    let folder = inbox_with(&[1, 2, 4_000_000_000]).with_uid_next(u32::MAX);
    let server = start_faulty_server(account_with(folder), None).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 3);
    assert_eq!(searches(&server).len(), MAX_SEARCHES_PER_WINDOW as usize);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(4_000_000_001)
    );
}

#[tokio::test]
async fn full_windows_archive_the_whole_folder_in_one_run() {
    let server =
        start_faulty_server(account_with(inbox_with(&[2, 3, 5, 8, 13, 21, 34])), None).await;
    let mut sink = MemorySink::default();
    let observer = RecordingObserver::default();

    let report = run_windowed(&server, &mut sink, &observer, 3).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 7);
    assert_eq!(fetch_count(&server), 7);
    assert_eq!(
        sink.commits
            .iter()
            .map(|cursor| cursor.uid_next)
            .collect::<Vec<_>>(),
        [6, 22]
    );
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(35)
    );
    assert_eq!(last_progress(&observer), Some((7, 7)));
}

#[tokio::test]
async fn full_windows_without_uidnext_resume_after_the_last_uid() {
    let account = account_with(inbox_with(&[1, 2, 3, 4, 5]));
    let server = start_faulty_server(account, Some(Fault::OmitUidNext)).await;
    let mut sink = MemorySink::default();

    let report = run_windowed(&server, &mut sink, &RecordingObserver::default(), 2).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 5);
    assert_eq!(fetch_count(&server), 5);
    assert_eq!(searches(&server), ["UID 1:*", "UID 3:*", "UID 5:*"]);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(6)
    );
}
