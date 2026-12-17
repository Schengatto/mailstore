use mailstore_core::{CancelReason, CoreError, SyncRunOutcome, SyncSummary};
use mailstore_imap::{
    FolderFailure, FolderFailureCode, FolderResult, SkipReason, SkippedMessage, SyncEvent,
    SyncReport,
};
use serde_json::{Value, json};

use crate::ipc::dto::{AccountKey, SyncProgress, SyncProgressEvent, finished_of, progress_of};

fn progress_json(event: SyncEvent) -> Value {
    serde_json::to_value(progress_of(event).unwrap()).unwrap()
}

fn summary_with(outcome: SyncRunOutcome, report: SyncReport) -> SyncSummary {
    SyncSummary { outcome, report }
}

fn finished_json(summary: SyncSummary) -> Value {
    serde_json::to_value(finished_of(summary)).unwrap()
}

#[test]
fn connecting_has_no_fields() {
    assert_eq!(
        progress_json(SyncEvent::Connecting),
        json!({ "kind": "Connecting" })
    );
}

#[test]
fn folders_listed_carries_the_total() {
    let event = SyncEvent::FoldersListed { total: 4 };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "FoldersListed", "total": 4 })
    );
}

#[test]
fn folder_started_uses_camel_case_fields() {
    let event = SyncEvent::FolderStarted {
        path: "INBOX".into(),
        index: 1,
        total_folders: 3,
        new_messages: 9,
    };

    assert_eq!(
        progress_json(event),
        json!({
            "kind": "FolderStarted", "path": "INBOX", "index": 1,
            "totalFolders": 3, "newMessages": 9,
        })
    );
}

#[test]
fn message_progress_carries_done_and_total() {
    let event = SyncEvent::MessageProgress {
        path: "INBOX".into(),
        done: 2,
        total: 5,
    };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "MessageProgress", "path": "INBOX", "done": 2, "total": 5 })
    );
}

#[test]
fn batch_committed_carries_the_message_count() {
    let event = SyncEvent::BatchCommitted {
        path: "INBOX".into(),
        messages: 50,
    };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "BatchCommitted", "path": "INBOX", "messages": 50 })
    );
}

#[test]
fn message_skipped_carries_the_reason() {
    let event = SyncEvent::MessageSkipped {
        path: "INBOX".into(),
        uid: 7,
        reason: SkipReason::Rejected,
    };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "MessageSkipped", "path": "INBOX", "uid": 7, "reason": "Rejected" })
    );
}

#[test]
fn folder_finished_reports_a_clean_folder_as_null_failure() {
    let event = SyncEvent::FolderFinished {
        path: "INBOX".into(),
        result: FolderResult::Completed,
    };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "FolderFinished", "path": "INBOX", "failure": null })
    );
}

#[test]
fn folder_finished_reports_the_failure_code() {
    let event = SyncEvent::FolderFinished {
        path: "Old".into(),
        result: FolderResult::Failed(FolderFailureCode::MissingUidValidity),
    };

    assert_eq!(
        progress_json(event),
        json!({ "kind": "FolderFinished", "path": "Old", "failure": "MissingUidValidity" })
    );
}

#[test]
fn the_engine_finished_event_is_dropped() {
    assert_eq!(
        progress_of(SyncEvent::Finished(SyncReport::default())),
        None
    );
}

#[test]
fn counts_above_u32_max_saturate() {
    let event = SyncEvent::FoldersListed { total: usize::MAX };

    assert_eq!(
        progress_of(event),
        Some(SyncProgress::FoldersListed { total: u32::MAX })
    );
}

#[test]
fn completed_summary_carries_the_report() {
    let report = SyncReport {
        messages_added: 3,
        placements_added: 4,
        folders_completed: 2,
        folders_failed: vec![FolderFailure {
            path: "Old".into(),
            code: FolderFailureCode::Rejected,
        }],
        skipped_messages: vec![SkippedMessage {
            path: "INBOX".into(),
            uid: 8,
            reason: SkipReason::MissingBody,
        }],
        skipped_messages_unlisted: 6,
        ..SyncReport::default()
    };

    let finished = finished_json(summary_with(SyncRunOutcome::Completed, report));

    assert_eq!(
        finished,
        json!({
            "kind": "Finished",
            "outcome": { "kind": "Completed" },
            "messagesAdded": 3,
            "placementsAdded": 4,
            "foldersCompleted": 2,
            "foldersFailed": [{ "path": "Old", "code": "Rejected" }],
            "skipped": [{ "path": "INBOX", "uid": 8, "reason": "MissingBody" }],
            "skippedUnlisted": 6,
        })
    );
}

#[test]
fn cancelled_summaries_carry_their_reason() {
    let by_user = summary_with(
        SyncRunOutcome::Cancelled(CancelReason::User),
        SyncReport::default(),
    );
    let by_lock = summary_with(
        SyncRunOutcome::Cancelled(CancelReason::VaultLocked),
        SyncReport::default(),
    );

    assert_eq!(
        finished_json(by_user)["outcome"],
        json!({ "kind": "Cancelled", "reason": "User" })
    );
    assert_eq!(
        finished_json(by_lock)["outcome"],
        json!({ "kind": "Cancelled", "reason": "VaultLocked" })
    );
}

#[test]
fn failed_summary_carries_the_ipc_error() {
    let failed = summary_with(
        SyncRunOutcome::Failed(CoreError::ReauthorizationRequired),
        SyncReport::default(),
    );

    assert_eq!(
        finished_json(failed)["outcome"],
        json!({ "kind": "Failed", "error": { "code": "ReauthorizationRequired" } })
    );
}

#[test]
fn report_counts_above_u32_max_saturate() {
    let report = SyncReport {
        messages_added: usize::MAX,
        ..SyncReport::default()
    };

    let finished = finished_json(summary_with(SyncRunOutcome::Completed, report));

    assert_eq!(finished["messagesAdded"], json!(u32::MAX));
}

#[test]
fn the_event_serializes_with_the_account_key_and_progress() {
    let account_id: AccountKey = serde_json::from_value(json!(1)).unwrap();
    let event = SyncProgressEvent {
        account_id,
        progress: progress_of(SyncEvent::FolderStarted {
            path: "INBOX".into(),
            index: 0,
            total_folders: 1,
            new_messages: 3,
        })
        .unwrap(),
    };

    assert_eq!(
        serde_json::to_value(event).unwrap(),
        json!({
            "accountId": 1,
            "progress": {
                "kind": "FolderStarted", "path": "INBOX", "index": 0,
                "totalFolders": 1, "newMessages": 3,
            },
        })
    );
}
