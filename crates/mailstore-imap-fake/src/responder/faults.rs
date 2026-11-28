use super::Reply;
use crate::request::Request;
use crate::script::{FakeFolder, FakeScript, Fault};

const SEARCH_FLOOD_LINES: usize = 2000;
const SEARCH_FLOOD_WIDTH: usize = 50;
const ENDLESS_BLOCK_LINES: usize = 1000;
const ENDLESS_LIST_LINE: &str = "* LIST (\\HasNoChildren) \"/\" \"Endless\"\r\n";
const ENDLESS_SEARCH_LINE: &str = "* SEARCH 1 2 3 4 5 6 7 8 9 10\r\n";
const ENDLESS_FETCH_LINE: &str = "* 1 FETCH (UID 4000000000 FLAGS ())\r\n";

pub(super) fn endless_reply(
    request: &Request,
    selected: Option<&str>,
    script: &FakeScript,
) -> Option<Reply> {
    let fetched_uid = request
        .arguments
        .first()
        .filter(|_| request.verb == "UID FETCH")
        .and_then(|uid| uid.parse::<u32>().ok());
    let line = script.faults.iter().find_map(|fault| match fault {
        Fault::EndlessList if request.verb == "LIST" => Some(ENDLESS_LIST_LINE),
        Fault::EndlessSearchOf(folder)
            if request.verb == "UID SEARCH" && selected == Some(*folder) =>
        {
            Some(ENDLESS_SEARCH_LINE)
        }
        Fault::EndlessFetchOf(uid) if fetched_uid == Some(*uid) => Some(ENDLESS_FETCH_LINE),
        _ => None,
    })?;
    Some(Reply::Repeat(line.repeat(ENDLESS_BLOCK_LINES).into_bytes()))
}

pub(super) fn search_flood(folder: &FakeFolder, highest_uid: u32) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::parse_request;
    use crate::script::{FakeAccount, ListenMode};

    fn script(fault: Fault) -> FakeScript {
        FakeScript::new(ListenMode::ImplicitTls, FakeAccount::new("user", "secret"))
            .with_fault(fault)
    }

    fn request(line: &str) -> Request {
        parse_request(line).expect("parsable request")
    }

    #[test]
    fn endless_list_repeats_list_lines() {
        let reply = endless_reply(
            &request("A1 LIST \"\" *\r\n"),
            None,
            &script(Fault::EndlessList),
        );

        assert!(matches!(reply, Some(Reply::Repeat(bytes)) if bytes.starts_with(b"* LIST")));
    }

    #[test]
    fn endless_search_repeats_only_for_the_selected_folder() {
        let faults = script(Fault::EndlessSearchOf("INBOX"));
        let search = request("A2 UID SEARCH UID 1:*\r\n");

        let inbox = endless_reply(&search, Some("INBOX"), &faults);
        let other = endless_reply(&search, Some("Sent"), &faults);

        assert!(matches!(inbox, Some(Reply::Repeat(bytes)) if bytes.starts_with(b"* SEARCH")));
        assert!(other.is_none());
    }

    #[test]
    fn endless_fetch_repeats_only_for_the_faulty_uid() {
        let faults = script(Fault::EndlessFetchOf(2));
        let faulty = request("A3 UID FETCH 2 (UID FLAGS BODY.PEEK[])\r\n");
        let healthy = request("A4 UID FETCH 3 (UID FLAGS BODY.PEEK[])\r\n");

        let endless = endless_reply(&faulty, Some("INBOX"), &faults);
        let normal = endless_reply(&healthy, Some("INBOX"), &faults);

        assert!(
            matches!(endless, Some(Reply::Repeat(bytes)) if bytes.starts_with(b"* 1 FETCH (UID 4000000000"))
        );
        assert!(normal.is_none());
    }
}
