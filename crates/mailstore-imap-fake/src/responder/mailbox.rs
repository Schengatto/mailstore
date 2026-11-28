use super::{ConnectionState, Reply, completed, tagged};
use crate::request::Request;
use crate::script::{FakeAccount, FakeFolder, FakeScript, Fault};

const SEARCH_FLOOD_LINES: usize = 2000;
const SEARCH_FLOOD_WIDTH: usize = 50;

pub(super) fn reply(request: &Request, state: &mut ConnectionState, script: &FakeScript) -> Reply {
    if !state.authenticated {
        return Reply::Send(tagged(&request.tag, "NO not authenticated"));
    }
    if script.closes_during(request, state.selected.as_deref()) {
        return Reply::Close(b"* BYE server shutting down\r\n".to_vec());
    }
    let account = &script.account;
    Reply::Send(match request.verb.as_str() {
        "LIST" if script.has_fault(Fault::RejectList) => tagged(&request.tag, "NO list refused"),
        "LIST" => list_reply(request, account),
        "EXAMINE" => examine_reply(request, state, script),
        "STATUS" => status_reply(request, script),
        _ => selected_reply(request, state, script),
    })
}

fn selected_reply(request: &Request, state: &ConnectionState, script: &FakeScript) -> Vec<u8> {
    let selected = state
        .selected
        .as_deref()
        .and_then(|name| script.account.folder(name));
    match selected {
        None => tagged(&request.tag, "NO no mailbox selected"),
        Some(folder) if request.verb == "UID SEARCH" && script.rejects_search_of(&folder.name) => {
            tagged(&request.tag, "NO search refused")
        }
        Some(folder) if request.verb == "UID SEARCH" => {
            search_reply(request, folder, script.floods_search_of(&folder.name))
        }
        Some(folder) => fetch_reply(request, folder, script),
    }
}

fn list_reply(request: &Request, account: &FakeAccount) -> Vec<u8> {
    let lines: String = account
        .folders
        .iter()
        .map(|folder| {
            let attribute = if folder.selectable {
                "\\HasNoChildren"
            } else {
                "\\Noselect"
            };
            format!("* LIST ({attribute}) \"/\" \"{}\"\r\n", folder.name)
        })
        .collect();
    completed(request, lines.as_bytes())
}

fn selectable_folder<'a>(request: &Request, account: &'a FakeAccount) -> Option<&'a FakeFolder> {
    let name = request.arguments.first()?;
    account.folder(name).filter(|folder| folder.selectable)
}

fn examine_reply(request: &Request, state: &mut ConnectionState, script: &FakeScript) -> Vec<u8> {
    state.selected = None;
    let Some(folder) = selectable_folder(request, &script.account) else {
        return tagged(&request.tag, "NO no such mailbox");
    };
    if script.rejects_examine_of(&folder.name) {
        return tagged(&request.tag, "NO examine refused");
    }
    state.selected = Some(folder.name.clone());
    let uid_next_line = if script.has_fault(Fault::OmitUidNext) {
        String::new()
    } else {
        format!(
            "* OK [UIDNEXT {}] predicted next UID\r\n",
            folder.uid_next()
        )
    };
    let mut body = format!(
        "* {} EXISTS\r\n* 0 RECENT\r\n* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n\
         * OK [UIDVALIDITY {}] UIDs valid\r\n{uid_next_line}",
        folder.messages.len(),
        folder.uid_validity,
    )
    .into_bytes();
    body.extend(tagged(&request.tag, "OK [READ-ONLY] EXAMINE completed"));
    body
}

fn status_reply(request: &Request, script: &FakeScript) -> Vec<u8> {
    let Some(folder) = selectable_folder(request, &script.account) else {
        return tagged(&request.tag, "NO no such mailbox");
    };
    let uid_next_item = if script.has_fault(Fault::OmitUidNext) {
        String::new()
    } else {
        format!(" UIDNEXT {}", folder.uid_next())
    };
    let line = format!(
        "* STATUS \"{}\" (MESSAGES {}{uid_next_item} UIDVALIDITY {})\r\n",
        folder.name,
        folder.messages.len(),
        folder.uid_validity
    );
    completed(request, line.as_bytes())
}

fn parse_bound(bound: &str, highest_uid: u32) -> Option<u32> {
    if bound == "*" {
        return Some(highest_uid);
    }
    bound.parse().ok()
}

fn uid_range(set: &str, highest_uid: u32) -> Option<(u32, u32)> {
    let (first, last) = set.split_once(':').unwrap_or((set, set));
    let first = parse_bound(first, highest_uid)?;
    let last = parse_bound(last, highest_uid)?;
    Some((first.min(last), first.max(last)))
}

fn search_flood(folder: &FakeFolder, highest_uid: u32) -> String {
    let line: String = folder
        .messages
        .iter()
        .map(|message| message.uid)
        .chain([highest_uid + 1000])
        .cycle()
        .take(SEARCH_FLOOD_WIDTH)
        .map(|uid| format!(" {uid}"))
        .collect();
    format!("* SEARCH{line}\r\n").repeat(SEARCH_FLOOD_LINES)
}

fn search_reply(request: &Request, folder: &FakeFolder, flood: bool) -> Vec<u8> {
    let highest_uid = folder.uid_next() - 1;
    let range = match request.arguments.as_slice() {
        [keyword, set] if keyword.eq_ignore_ascii_case("UID") => uid_range(set, highest_uid),
        _ => None,
    };
    let Some((lowest, highest)) = range else {
        return tagged(&request.tag, "BAD invalid search criteria");
    };
    let mut matching: Vec<u32> = folder
        .messages
        .iter()
        .map(|message| message.uid)
        .filter(|uid| (lowest..=highest).contains(uid))
        .collect();
    matching.sort_unstable();
    let uids: String = matching.iter().map(|uid| format!(" {uid}")).collect();
    let flood_lines = if flood {
        search_flood(folder, highest_uid)
    } else {
        String::new()
    };
    let reply = format!("{flood_lines}* SEARCH{uids}\r\n");
    completed(request, reply.as_bytes())
}

fn fetch_reply(request: &Request, folder: &FakeFolder, script: &FakeScript) -> Vec<u8> {
    let Some(uid) = request.arguments.first().and_then(|uid| uid.parse().ok()) else {
        return tagged(&request.tag, "BAD invalid UID");
    };
    if script.rejects_fetch_of(uid) {
        return tagged(&request.tag, "NO fetch refused");
    }
    if script.empties_body_of(uid) {
        return completed(request, b"");
    }
    let found = folder
        .messages
        .iter()
        .enumerate()
        .find(|(_, message)| message.uid == uid);
    let Some((index, message)) = found else {
        return completed(request, b"");
    };
    let mut body = format!(
        "* {} FETCH (UID {} FLAGS ({}) BODY[] {{{}}}\r\n",
        index + 1,
        message.uid,
        message.flags.join(" "),
        message.raw.len()
    )
    .into_bytes();
    body.extend(&message.raw);
    body.extend(b")\r\n");
    completed(request, &body)
}
