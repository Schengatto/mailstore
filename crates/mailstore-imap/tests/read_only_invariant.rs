#[cfg(test)]
mod support;

use mailstore_imap::{Folder, ImapError, ReadOnlySession, TlsMode, UidRange};
use mailstore_imap_fake::{FakeImapServer, ListenMode, RecordedCommand, read_only_violations};
use support::{WALKED_MESSAGE_COUNT, open_session, start_walk_server};

const REQUIRED_VERBS: [&str; 7] = [
    "LOGIN",
    "LIST",
    "STATUS",
    "EXAMINE",
    "UID SEARCH",
    "UID FETCH",
    "LOGOUT",
];

async fn walk_folder(session: &mut ReadOnlySession, folder: &Folder) -> Result<usize, ImapError> {
    session.status(&folder.name).await?;
    session.examine(&folder.name).await?;
    let uids = session.search_uids(UidRange::starting_at(1)?).await?;
    for uid in &uids {
        session.fetch_message(*uid).await?;
    }
    Ok(uids.len())
}

async fn walk_account(session: &mut ReadOnlySession) -> Result<usize, ImapError> {
    let mut fetched = 0;
    for folder in session.list_folders().await? {
        if folder.selectable {
            fetched += walk_folder(session, &folder).await?;
        }
    }
    Ok(fetched)
}

async fn walk_and_logout(server: &FakeImapServer, tls_mode: TlsMode) -> Vec<RecordedCommand> {
    let mut session = open_session(server, tls_mode)
        .await
        .unwrap_or_else(|error| panic!("session should open: {error}"));
    let fetched = walk_account(&mut session)
        .await
        .unwrap_or_else(|error| panic!("walk should succeed: {error}"));
    assert_eq!(fetched, WALKED_MESSAGE_COUNT);
    assert!(session.logout().await.is_ok());
    server.commands()
}

fn assert_walk_was_read_only(commands: &[RecordedCommand]) {
    assert_eq!(read_only_violations(commands), Vec::<String>::new());
    for verb in REQUIRED_VERBS {
        assert!(
            commands.iter().any(|command| command.verb == verb),
            "no {verb} command was recorded"
        );
    }
}

#[tokio::test]
async fn full_account_walk_over_tls_is_read_only() {
    let server = start_walk_server(ListenMode::ImplicitTls).await;

    let commands = walk_and_logout(&server, TlsMode::Tls).await;

    assert_walk_was_read_only(&commands);
    assert!(commands.iter().all(|command| command.encrypted));
}

#[tokio::test]
async fn full_account_walk_over_starttls_is_read_only() {
    let server = start_walk_server(ListenMode::StartTls).await;

    let commands = walk_and_logout(&server, TlsMode::StartTls).await;

    assert_walk_was_read_only(&commands);
    let plaintext: Vec<&str> = commands
        .iter()
        .filter(|command| !command.encrypted)
        .map(|command| command.verb.as_str())
        .collect();
    assert_eq!(plaintext, ["STARTTLS"]);
}
