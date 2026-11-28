#[cfg(test)]
mod support;

use mailstore_imap::{FailureCode, FolderResult, SyncEvent, SyncOutcome, SyncReport};
use mailstore_imap_fake::{FakeAccount, FakeFolder, read_only_violations};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, run_sync, start_sync_server};

const SERVER_UID_VALIDITY: u32 = 7;
const SELECTABLE_PATHS: [&str; 3] = ["INBOX", "Sent Items", "INBOX/Archivio 2024"];

fn numbered_message(number: u32) -> Vec<u8> {
    format!("Subject: message {number}\r\n\r\nbody {number}\r\n").into_bytes()
}

fn folder_with_messages(name: &str, count: u32) -> FakeFolder {
    (1..=count).fold(FakeFolder::new(name, SERVER_UID_VALIDITY), |folder, uid| {
        folder.with_message(uid, &numbered_message(uid))
    })
}

fn sync_account() -> FakeAccount {
    FakeAccount::new(USERNAME, PASSWORD)
        .with_folder(folder_with_messages("INBOX", 3))
        .with_folder(
            FakeFolder::new("Sent Items", SERVER_UID_VALIDITY)
                .with_message(1, b"Subject: sent\r\n\r\nsent body\r\n"),
        )
        .with_folder(
            FakeFolder::new("INBOX/Archivio 2024", SERVER_UID_VALIDITY)
                .with_message(1, b"Subject: archived\r\n\r\narchived body\r\n"),
        )
        .with_folder(FakeFolder::new("Archive", 8).not_selectable())
}

async fn first_run() -> (SyncReport, MemorySink, RecordingObserver) {
    let server = start_sync_server(sync_account()).await;
    let mut sink = MemorySink::default();
    let observer = RecordingObserver::default();
    let report = run_sync(&server, &mut sink, &observer).await;
    (report, sink, observer)
}

#[tokio::test]
async fn first_run_archives_every_selectable_folder() {
    let (report, sink, _) = first_run().await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 5);
    assert_eq!(report.placements_added, 5);
    assert_eq!(report.folders_completed, 3);
    assert_eq!(sink.paths(), SELECTABLE_PATHS);
    assert!(sink.synced);
}

#[tokio::test]
async fn not_selectable_folder_is_never_examined() {
    let server = start_sync_server(sync_account()).await;

    run_sync(
        &server,
        &mut MemorySink::default(),
        &RecordingObserver::default(),
    )
    .await;

    let examined: Vec<String> = server
        .commands()
        .into_iter()
        .filter(|command| command.verb == "EXAMINE")
        .map(|command| command.arguments)
        .collect();
    assert_eq!(
        examined,
        ["\"INBOX\"", "\"Sent Items\"", "\"INBOX/Archivio 2024\""]
    );
}

#[tokio::test]
async fn run_respects_read_only_invariant() {
    let server = start_sync_server(sync_account()).await;

    run_sync(
        &server,
        &mut MemorySink::default(),
        &RecordingObserver::default(),
    )
    .await;

    assert_eq!(
        read_only_violations(&server.commands()),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn events_follow_the_run() {
    let (report, _, observer) = first_run().await;

    let events = observer.events();
    assert_eq!(events.first(), Some(&SyncEvent::Connecting));
    assert_eq!(events.get(1), Some(&SyncEvent::FoldersListed { total: 3 }));
    assert_eq!(events.last(), Some(&SyncEvent::Finished(report)));
    let started: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            SyncEvent::FolderStarted { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    let finished: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            SyncEvent::FolderFinished {
                path,
                result: FolderResult::Completed,
            } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(started, SELECTABLE_PATHS);
    assert_eq!(finished, SELECTABLE_PATHS);
    assert!(events.contains(&SyncEvent::FolderStarted {
        path: "INBOX".to_owned(),
        index: 0,
        total_folders: 3,
        new_messages: 3,
    }));
    let inbox_progress: Vec<(usize, usize)> = events
        .iter()
        .filter_map(|event| match event {
            SyncEvent::MessageProgress { path, done, total } if path == "INBOX" => {
                Some((*done, *total))
            }
            _ => None,
        })
        .collect();
    assert_eq!(inbox_progress, [(1, 3), (2, 3), (3, 3)]);
}

#[tokio::test]
async fn final_watermark_follows_the_last_found_uid() {
    let (_, sink, _) = first_run().await;

    let cursor = sink.cursor_of("INBOX").expect("INBOX has a cursor");

    assert_eq!(cursor.uid_next, 4);
    assert_eq!(cursor.uid_validity, SERVER_UID_VALIDITY);
}

#[tokio::test]
async fn commits_every_fifty_messages() {
    let account =
        FakeAccount::new(USERNAME, PASSWORD).with_folder(folder_with_messages("INBOX", 120));
    let server = start_sync_server(account).await;
    let mut sink = MemorySink::default();

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    let committed: Vec<u32> = sink.commits.iter().map(|cursor| cursor.uid_next).collect();
    let completed: Vec<u32> = sink
        .completions
        .iter()
        .map(|cursor| cursor.uid_next)
        .collect();
    assert_eq!(report.messages_added, 120);
    assert_eq!(committed, [51, 101]);
    assert_eq!(completed, [121]);
}

#[tokio::test]
async fn sink_error_ends_run() {
    let server = start_sync_server(sync_account()).await;
    let mut sink = MemorySink::failing_after(2);

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Archive));
    assert_eq!(report.messages_added, 0);
    assert_eq!(report.placements_added, 0);
    assert_eq!(
        report.archive_error.as_deref(),
        Some("archive sink failed: memory sink failure")
    );
    assert_eq!(sink.calls_after_failure, 0);
    assert!(sink.commits.is_empty());
    assert!(sink.completions.is_empty());
    assert!(!sink.synced);
    assert_eq!(sink.folder_cursor_calls, 1);
}

#[tokio::test]
async fn report_counts_only_committed_batches() {
    let account =
        FakeAccount::new(USERNAME, PASSWORD).with_folder(folder_with_messages("INBOX", 120));
    let server = start_sync_server(account).await;
    let mut sink = MemorySink::failing_after(60);

    let report = run_sync(&server, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Failed(FailureCode::Archive));
    assert_eq!(sink.commits.len(), 1);
    assert_eq!(report.messages_added, 50);
    assert_eq!(report.placements_added, 50);
    assert!(report.archive_error.is_some());
}

#[tokio::test]
async fn empty_folder_is_marked_at_uidnext_and_not_searched_again() {
    let account = FakeAccount::new(USERNAME, PASSWORD)
        .with_folder(FakeFolder::new("INBOX", SERVER_UID_VALIDITY).with_uid_next(9000));
    let mut sink = MemorySink::default();
    run_sync(
        &start_sync_server(account.clone()).await,
        &mut sink,
        &RecordingObserver::default(),
    )
    .await;
    let second = start_sync_server(account).await;

    let report = run_sync(&second, &mut sink, &RecordingObserver::default()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(
        sink.cursor_of("INBOX").map(|cursor| cursor.uid_next),
        Some(9000)
    );
    assert!(
        second
            .commands()
            .iter()
            .all(|command| command.verb != "UID SEARCH")
    );
}
