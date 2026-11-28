mod faults;
mod mailbox;
mod sign_in;

use crate::request::Request;
use crate::script::FakeScript;

pub(crate) use sign_in::{authenticate_outcome, bearer_matches};

#[derive(Debug, Default)]
pub(crate) struct ConnectionState {
    pub encrypted: bool,
    pub authenticated: bool,
    pub selected: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Send(Vec<u8>),
    UpgradeToTls(Vec<u8>),
    Challenge,
    Close(Vec<u8>),
    Repeat(Vec<u8>),
}

pub(crate) fn respond(
    request: &Request,
    state: &mut ConnectionState,
    script: &FakeScript,
) -> Reply {
    match request.verb.as_str() {
        "CAPABILITY" => sign_in::capability_reply(request, state),
        "STARTTLS" => sign_in::starttls_reply(request, state, script),
        "LOGIN" => sign_in::login_reply(request, state, script),
        "AUTHENTICATE" => sign_in::authenticate_reply(request, state),
        "LOGOUT" => sign_in::logout_reply(request),
        "LIST" | "EXAMINE" | "STATUS" | "UID SEARCH" | "UID FETCH" => {
            mailbox::reply(request, state, script)
        }
        _ => Reply::Send(tagged(&request.tag, "BAD unsupported command")),
    }
}

pub(crate) fn greeting(state: &ConnectionState) -> Vec<u8> {
    let capabilities = sign_in::capabilities(state);
    format!("* OK [CAPABILITY {capabilities}] fake IMAP server ready\r\n").into_bytes()
}

fn tagged(tag: &str, text: &str) -> Vec<u8> {
    format!("{tag} {text}\r\n").into_bytes()
}

fn completed(request: &Request, untagged: &[u8]) -> Vec<u8> {
    let mut body = untagged.to_vec();
    let completion = format!("OK {} completed", request.verb);
    body.extend(tagged(&request.tag, &completion));
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::parse_request;
    use crate::script::{FakeAccount, FakeFolder, ListenMode};

    fn script() -> FakeScript {
        let folder = FakeFolder::new("INBOX", 7)
            .with_message(1, b"one")
            .with_message(2, b"two")
            .with_message(3, b"three");
        let account = FakeAccount::new("user", "secret").with_folder(folder);
        FakeScript::new(ListenMode::ImplicitTls, account)
    }

    fn answer(line: &str, state: &mut ConnectionState) -> String {
        let Some(request) = parse_request(line) else {
            return String::new();
        };
        match respond(&request, state, &script()) {
            Reply::Send(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            _ => String::new(),
        }
    }

    fn signed_in(selected: Option<&str>) -> ConnectionState {
        ConnectionState {
            encrypted: true,
            authenticated: true,
            selected: selected.map(str::to_owned),
        }
    }

    #[test]
    fn search_from_beyond_highest_uid_matches_highest() {
        let mut state = signed_in(Some("INBOX"));

        let reply = answer("A1 UID SEARCH UID 9:*\r\n", &mut state);

        assert_eq!(reply, "* SEARCH 3\r\nA1 OK UID SEARCH completed\r\n");
    }

    #[test]
    fn examine_reply_is_read_only() {
        let mut state = signed_in(None);

        let reply = answer("A2 EXAMINE \"INBOX\"\r\n", &mut state);

        assert!(reply.contains("[UIDVALIDITY 7]"));
        assert!(reply.contains("[UIDNEXT 4]"));
        assert!(reply.ends_with("A2 OK [READ-ONLY] EXAMINE completed\r\n"));
        assert_eq!(state.selected.as_deref(), Some("INBOX"));

        let missing = answer("A3 EXAMINE \"Missing\"\r\n", &mut state);

        assert_eq!(missing, "A3 NO no such mailbox\r\n");
        assert_eq!(state.selected, None);
    }

    #[test]
    fn unauthenticated_requests_are_refused() {
        let mut state = ConnectionState::default();

        let store = answer("A1 STORE 1 +FLAGS (\\Seen)\r\n", &mut state);
        let examine = answer("A2 EXAMINE \"INBOX\"\r\n", &mut state);

        assert_eq!(store, "A1 BAD unsupported command\r\n");
        assert_eq!(examine, "A2 NO not authenticated\r\n");
    }
}
