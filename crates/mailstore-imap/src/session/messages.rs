use async_imap::imap_proto::{AttributeValue, MailboxDatum, Response};
use std::collections::BTreeSet;

use super::ReadOnlySession;
use super::reply::ReplyLine;
use crate::error::ImapError;

const FETCH_ITEMS: &str = "(UID FLAGS BODY.PEEK[])";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UidRange {
    first: u32,
    last: Option<u32>,
}

impl UidRange {
    pub fn starting_at(first: u32) -> Result<Self, ImapError> {
        if first == 0 {
            return Err(ImapError::InvalidUidRange);
        }
        Ok(Self { first, last: None })
    }

    pub fn between(first: u32, last: u32) -> Result<Self, ImapError> {
        if first == 0 || last < first {
            return Err(ImapError::InvalidUidRange);
        }
        Ok(Self {
            first,
            last: Some(last),
        })
    }

    fn search_query(self) -> String {
        match self.last {
            Some(last) => format!("UID {}:{last}", self.first),
            None => format!("UID {}:*", self.first),
        }
    }

    fn contains(self, uid: u32) -> bool {
        uid >= self.first && self.last.is_none_or(|last| uid <= last)
    }
}

struct LowestUids {
    range: UidRange,
    limit: usize,
    uids: BTreeSet<u32>,
}

impl LowestUids {
    fn new(range: UidRange, limit: usize) -> Self {
        Self {
            range,
            limit,
            uids: BTreeSet::new(),
        }
    }

    fn keep(&mut self, uid: u32) {
        if !self.range.contains(uid) {
            return;
        }
        self.uids.insert(uid);
        if self.uids.len() > self.limit {
            self.uids.pop_last();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedMessage {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
}

impl ReadOnlySession {
    pub async fn search_uids(&mut self, range: UidRange) -> Result<Vec<u32>, ImapError> {
        self.search_lowest_uids(range, usize::MAX).await
    }

    pub async fn search_lowest_uids(
        &mut self,
        range: UidRange,
        limit: usize,
    ) -> Result<Vec<u32>, ImapError> {
        let tag = self
            .inner
            .run_command(format!("UID SEARCH {}", range.search_query()))
            .await?;
        let mut lowest = LowestUids::new(range, limit);
        self.read_tagged_reply(&tag, |response| {
            if let Response::MailboxData(MailboxDatum::Search(found)) = response {
                found.iter().for_each(|uid| lowest.keep(*uid));
            }
        })
        .await?;
        Ok(lowest.uids.into_iter().collect())
    }

    pub async fn fetch_message(&mut self, uid: u32) -> Result<FetchedMessage, ImapError> {
        let tag = self
            .inner
            .run_command(format!("UID FETCH {uid} {FETCH_ITEMS}"))
            .await?;
        let mut found = None;
        self.read_reply_with_payload(&tag, |response| {
            if found.is_none() {
                found = message_from_response(uid, response);
                if found.is_some() {
                    return ReplyLine::Payload;
                }
            }
            ReplyLine::Charged
        })
        .await?;
        found.ok_or(ImapError::MissingBody(uid))
    }
}

fn message_from_response(uid: u32, response: &Response<'_>) -> Option<FetchedMessage> {
    let Response::Fetch(_, attributes) = response else {
        return None;
    };
    if !attributes
        .iter()
        .any(|attribute| matches!(attribute, AttributeValue::Uid(found) if *found == uid))
    {
        return None;
    }
    let raw = attributes.iter().find_map(|attribute| match attribute {
        AttributeValue::BodySection {
            section: None,
            data: Some(body),
            ..
        }
        | AttributeValue::Rfc822(Some(body)) => Some(body.to_vec()),
        _ => None,
    })?;
    let flags = attributes
        .iter()
        .filter_map(|attribute| match attribute {
            AttributeValue::Flags(names) => Some(names),
            _ => None,
        })
        .flatten()
        .map(|name| name.to_string())
        .collect();
    Some(FetchedMessage { uid, flags, raw })
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;

    #[test]
    fn uid_range_rejects_zero_and_inverted_bounds() {
        assert!(matches!(
            UidRange::starting_at(0),
            Err(ImapError::InvalidUidRange)
        ));
        assert!(matches!(
            UidRange::between(0, 5),
            Err(ImapError::InvalidUidRange)
        ));
        assert!(matches!(
            UidRange::between(5, 4),
            Err(ImapError::InvalidUidRange)
        ));
    }

    #[test]
    fn uid_range_formats_search_query() {
        let open = UidRange::starting_at(1).expect("valid range");
        let closed = UidRange::between(1, 5000).expect("valid range");

        assert_eq!(open.search_query(), "UID 1:*");
        assert_eq!(closed.search_query(), "UID 1:5000");
        assert!(closed.contains(5000));
        assert!(!closed.contains(5001));
        assert!(open.contains(u32::MAX));
    }

    #[test]
    fn single_uid_range_formats_and_contains_only_that_uid() {
        let single = UidRange::between(7, 7).expect("valid range");

        assert_eq!(single.search_query(), "UID 7:7");
        assert!(single.contains(7));
        assert!(!single.contains(8));
    }

    #[test]
    fn lowest_uids_keep_only_the_lowest_distinct_uids_in_range() {
        let range = UidRange::between(2, 50).expect("valid range");
        let mut lowest = LowestUids::new(range, 3);

        [40, 1, 9, 9, 51, 3, 30, 2]
            .into_iter()
            .for_each(|uid| lowest.keep(uid));

        assert_eq!(lowest.uids.into_iter().collect::<Vec<_>>(), [2, 3, 9]);
    }

    fn fetch_response(attributes: Vec<AttributeValue<'static>>) -> Response<'static> {
        Response::Fetch(1, attributes)
    }

    fn full_body(raw: &'static [u8]) -> AttributeValue<'static> {
        AttributeValue::BodySection {
            section: None,
            index: None,
            data: Some(Cow::Borrowed(raw)),
        }
    }

    #[test]
    fn requested_fetch_yields_uid_flags_and_body() {
        let response = fetch_response(vec![
            AttributeValue::Uid(5),
            AttributeValue::Flags(vec![Cow::Borrowed("\\Seen"), Cow::Borrowed("$Label")]),
            full_body(b"Subject: hi\r\n\r\nbody"),
        ]);

        let message = message_from_response(5, &response);

        assert_eq!(
            message,
            Some(FetchedMessage {
                uid: 5,
                flags: vec!["\\Seen".to_owned(), "$Label".to_owned()],
                raw: b"Subject: hi\r\n\r\nbody".to_vec(),
            })
        );
    }

    #[test]
    fn fetch_of_another_uid_or_without_body_yields_nothing() {
        let other_uid = fetch_response(vec![AttributeValue::Uid(6), full_body(b"x")]);
        let without_body = fetch_response(vec![
            AttributeValue::Uid(5),
            AttributeValue::BodySection {
                section: None,
                index: None,
                data: None,
            },
        ]);
        let not_a_fetch = Response::MailboxData(MailboxDatum::Exists(9));

        assert_eq!(message_from_response(5, &other_uid), None);
        assert_eq!(message_from_response(5, &without_body), None);
        assert_eq!(message_from_response(5, &not_a_fetch), None);
    }
}
