#[cfg(test)]
mod support;

use mailstore_imap::{SkipReason, SyncEvent, SyncReport};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, Fault, ListenMode};
use support::memory_sink::MemorySink;
use support::recording_observer::RecordingObserver;
use support::{PASSWORD, USERNAME, run_sync};

const LISTED_SKIP_CAP: u32 = 1000;

fn inbox_with_uids(uids: impl Iterator<Item = u32>) -> FakeFolder {
    uids.fold(FakeFolder::new("INBOX", 7), |folder, uid| {
        folder.with_message(
            uid,
            format!("Subject: {uid}\r\n\r\nbody {uid}\r\n").as_bytes(),
        )
    })
}

#[cfg(test)]
async fn sync_inbox(
    message_count: u32,
    faults: impl Iterator<Item = Fault>,
) -> (SyncReport, Vec<SyncEvent>) {
    let account =
        FakeAccount::new(USERNAME, PASSWORD).with_folder(inbox_with_uids(1..=message_count));
    let script = faults.fold(
        FakeScript::new(ListenMode::ImplicitTls, account),
        FakeScript::with_fault,
    );
    let server = FakeImapServer::start(script)
        .await
        .expect("fake server starts");
    let observer = RecordingObserver::default();
    let report = run_sync(&server, &mut MemorySink::default(), &observer).await;
    (report, observer.events())
}

fn committed_batches(events: &[SyncEvent]) -> Vec<usize> {
    events
        .iter()
        .filter_map(|event| match event {
            SyncEvent::BatchCommitted { path, messages } if path == "INBOX" => Some(*messages),
            _ => None,
        })
        .collect()
}

fn skip_events(events: &[SyncEvent]) -> Vec<(u32, SkipReason)> {
    events
        .iter()
        .filter_map(|event| match event {
            SyncEvent::MessageSkipped { path, uid, reason } if path == "INBOX" => {
                Some((*uid, *reason))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn batch_committed_sums_to_committed_messages() {
    let (report, events) = sync_inbox(120, std::iter::empty()).await;

    let batches = committed_batches(&events);

    assert_eq!(batches, [50, 50, 20]);
    assert_eq!(batches.iter().sum::<usize>(), 120);
    assert_eq!(report.messages_added, 120);
}

#[tokio::test]
async fn missing_body_emits_message_skipped() {
    let (_, events) = sync_inbox(4, std::iter::once(Fault::EmptyBodyFor(3))).await;

    assert_eq!(skip_events(&events), [(3, SkipReason::MissingBody)]);
}

#[tokio::test]
async fn skips_past_list_cap_still_emit() {
    let skipped_count = LISTED_SKIP_CAP + 1;

    let (report, events) =
        sync_inbox(skipped_count, (1..=skipped_count).map(Fault::EmptyBodyFor)).await;

    let skipped = skip_events(&events);
    assert_eq!(skipped.len(), 1001);
    assert!(
        skipped
            .iter()
            .all(|(_, reason)| *reason == SkipReason::MissingBody)
    );
    assert_eq!(report.skipped_messages.len(), 1000);
    assert_eq!(report.skipped_messages_unlisted, 1);
    assert!(committed_batches(&events).is_empty());
}
