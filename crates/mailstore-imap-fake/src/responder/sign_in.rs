use super::{ConnectionState, Reply, completed, tagged};
use crate::request::Request;
use crate::script::{FakeAccount, FakeScript, Fault, ListenMode};

pub(super) fn capabilities(state: &ConnectionState) -> &'static str {
    if state.encrypted {
        "IMAP4rev1 AUTH=XOAUTH2"
    } else {
        "IMAP4rev1 STARTTLS LOGINDISABLED"
    }
}

pub(super) fn capability_reply(request: &Request, state: &ConnectionState) -> Reply {
    let untagged = format!("* CAPABILITY {}\r\n", capabilities(state));
    Reply::Send(completed(request, untagged.as_bytes()))
}

pub(super) fn starttls_reply(
    request: &Request,
    state: &ConnectionState,
    script: &FakeScript,
) -> Reply {
    if state.encrypted || script.mode == ListenMode::ImplicitTls {
        return Reply::Send(tagged(&request.tag, "BAD STARTTLS not available"));
    }
    if script.has_fault(Fault::RefuseStartTls) {
        return Reply::Send(tagged(&request.tag, "NO STARTTLS refused"));
    }
    Reply::UpgradeToTls(tagged(&request.tag, "OK Begin TLS negotiation now"))
}

pub(super) fn login_reply(
    request: &Request,
    state: &mut ConnectionState,
    script: &FakeScript,
) -> Reply {
    if !state.encrypted {
        return Reply::Send(tagged(&request.tag, "BAD LOGIN disabled before TLS"));
    }
    let account = &script.account;
    let credentials_match = matches!(
        request.arguments.as_slice(),
        [user, password] if *user == account.username && *password == account.password
    );
    if !credentials_match {
        let text = "NO [AUTHENTICATIONFAILED] invalid credentials";
        return Reply::Send(tagged(&request.tag, text));
    }
    state.authenticated = true;
    Reply::Send(completed(request, b""))
}

pub(super) fn authenticate_reply(request: &Request, state: &ConnectionState) -> Reply {
    let mechanism_is_xoauth2 = request
        .arguments
        .first()
        .is_some_and(|mechanism| mechanism.eq_ignore_ascii_case("XOAUTH2"));
    if state.encrypted && mechanism_is_xoauth2 {
        return Reply::Challenge;
    }
    Reply::Send(tagged(&request.tag, "BAD AUTHENTICATE not available"))
}

pub(super) fn logout_reply(request: &Request) -> Reply {
    Reply::Close(completed(request, b"* BYE logging out\r\n"))
}

pub(crate) fn bearer_matches(decoded: &[u8], account: &FakeAccount) -> bool {
    account.access_token.as_ref().is_some_and(|token| {
        let expected = format!("user={}\x01auth=Bearer {token}\x01\x01", account.username);
        decoded == expected.as_bytes()
    })
}

pub(crate) fn authenticate_outcome(
    tag: &str,
    accepted: bool,
    state: &mut ConnectionState,
) -> Vec<u8> {
    if accepted {
        state.authenticated = true;
        return tagged(tag, "OK AUTHENTICATE completed");
    }
    tagged(tag, "NO [AUTHENTICATIONFAILED] invalid token")
}
