#[cfg(test)]
mod support;

use std::time::{Duration, Instant};

use mailstore_imap::{FolderState, FolderStatus, ImapError, Timeouts, UidRange};
use mailstore_imap_fake::Fault;
use support::{SECOND_MESSAGE, open_archive_session, start_archive_server};

#[tokio::test]
async fn list_folders_reports_delimiter_and_selectability() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;

    let Ok(folders) = session.list_folders().await else {
        panic!("listing should succeed");
    };

    assert_eq!(folders.len(), 3);
    assert!(
        folders
            .iter()
            .all(|folder| folder.delimiter.as_deref() == Some("/"))
    );
    let selectable: Vec<(&str, bool)> = folders
        .iter()
        .map(|folder| (folder.name.as_str(), folder.selectable))
        .collect();
    assert!(selectable.contains(&("INBOX", true)));
    assert!(selectable.contains(&("Archive", false)));
    assert!(selectable.contains(&("Archive/2024", true)));
}

#[tokio::test]
async fn examine_reports_folder_state() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;

    let state = session.examine("INBOX").await;

    assert!(matches!(
        state,
        Ok(FolderState {
            uid_validity: 7,
            uid_next: Some(4),
            exists: 3
        })
    ));
}

#[tokio::test]
async fn status_reports_counts_without_selecting() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;

    let status = session.status("Archive/2024").await;

    assert!(matches!(
        status,
        Ok(FolderStatus {
            messages: 1,
            uid_validity: Some(9),
            uid_next: Some(11)
        })
    ));
    assert!(
        server
            .commands()
            .iter()
            .all(|command| command.verb != "EXAMINE")
    );
}

#[tokio::test]
async fn search_uids_returns_ascending_uids_in_range() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());
    let Ok(bounded) = UidRange::between(2, 3) else {
        panic!("range should be valid");
    };
    let Ok(open) = UidRange::starting_at(1) else {
        panic!("range should be valid");
    };

    let bounded_uids = session.search_uids(bounded).await;
    let open_uids = session.search_uids(open).await;

    assert!(matches!(bounded_uids.as_deref(), Ok([2, 3])));
    assert!(matches!(open_uids.as_deref(), Ok([1, 2, 3])));
}

#[tokio::test]
async fn search_from_beyond_last_uid_returns_nothing() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());
    let Ok(beyond) = UidRange::starting_at(4) else {
        panic!("range should be valid");
    };

    let uids = session.search_uids(beyond).await;

    assert!(matches!(uids.as_deref(), Ok([])));
}

#[tokio::test]
async fn fetch_message_returns_raw_bytes_and_flags() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());

    let Ok(message) = session.fetch_message(2).await else {
        panic!("fetch should succeed");
    };

    assert_eq!(message.uid, 2);
    assert_eq!(message.raw, SECOND_MESSAGE);
    assert_eq!(message.flags, ["\\Seen"]);
    let commands = server.commands();
    let Some(fetch) = commands.iter().find(|command| command.verb == "UID FETCH") else {
        panic!("a UID FETCH should be recorded");
    };
    assert_eq!(fetch.arguments, "2 (UID FLAGS BODY.PEEK[])");
}

#[tokio::test]
async fn fetch_of_unknown_uid_reports_missing_body() {
    let server = start_archive_server(None).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());

    let result = session.fetch_message(99).await;

    assert!(matches!(result, Err(ImapError::MissingBody(99))));
}

#[tokio::test]
async fn stalled_command_hits_inactivity_timeout() {
    let server = start_archive_server(Some(Fault::StallOn("UID FETCH"))).await;
    let timeouts = Timeouts {
        handshake: Duration::from_secs(10),
        inactivity: Duration::from_millis(300),
    };
    let mut session = open_archive_session(&server, timeouts).await;
    assert!(session.examine("INBOX").await.is_ok());
    let started = Instant::now();

    let result = session.fetch_message(1).await;

    assert!(matches!(result, Err(ImapError::Timeout)));
    assert!(started.elapsed() < Duration::from_secs(2));
}

async fn search_inbox_with(fault: Fault) -> Result<Vec<u32>, ImapError> {
    let server = start_archive_server(Some(fault)).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());
    let Ok(open) = UidRange::starting_at(1) else {
        panic!("range should be valid");
    };
    session.search_uids(open).await
}

#[tokio::test]
async fn rejected_search_is_an_error_not_an_empty_result() {
    let uids = search_inbox_with(Fault::RejectSearchOf("INBOX")).await;

    assert!(matches!(uids, Err(ImapError::Rejected(_))));
}

#[tokio::test]
async fn search_cut_off_by_bye_reports_a_closed_connection() {
    let uids = search_inbox_with(Fault::CloseDuringSearchOf("INBOX")).await;

    assert!(matches!(uids, Err(ImapError::ConnectionClosed)));
}

#[tokio::test]
async fn rejected_list_is_an_error_not_an_empty_list() {
    let server = start_archive_server(Some(Fault::RejectList)).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;

    let folders = session.list_folders().await;

    assert!(matches!(folders, Err(ImapError::Rejected(_))));
}

#[tokio::test]
async fn examine_cut_off_by_bye_reports_a_closed_connection() {
    let server = start_archive_server(Some(Fault::CloseDuringExamineOf("INBOX"))).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;

    let state = session.examine("INBOX").await;

    assert!(matches!(state, Err(ImapError::ConnectionClosed)));
}

#[tokio::test]
async fn flooded_search_keeps_only_distinct_uids_in_range() {
    let server = start_archive_server(Some(Fault::FloodSearchOf("INBOX"))).await;
    let mut session = open_archive_session(&server, Timeouts::default()).await;
    assert!(session.examine("INBOX").await.is_ok());
    let Ok(bounded) = UidRange::between(2, 3) else {
        panic!("range should be valid");
    };

    let uids = session.search_uids(bounded).await;

    assert!(matches!(uids.as_deref(), Ok([2, 3])));
}
