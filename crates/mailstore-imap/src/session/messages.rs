use async_imap::imap_proto::{MailboxDatum, Response};
use async_imap::types::{Fetch, Flag};
use futures_util::{Stream, TryStreamExt};
use std::collections::BTreeSet;
use std::pin::pin;

use super::ReadOnlySession;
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
        let responses = self.inner.uid_fetch(uid.to_string(), FETCH_ITEMS).await?;
        let found = first_message(responses, uid).await?;
        self.drain_unsolicited();
        found.ok_or(ImapError::MissingBody(uid))
    }
}

async fn first_message<S>(responses: S, uid: u32) -> Result<Option<FetchedMessage>, ImapError>
where
    S: Stream<Item = Result<Fetch, async_imap::error::Error>>,
{
    let mut responses = pin!(responses);
    let mut found = None;
    while let Some(fetch) = responses.try_next().await? {
        found = found.or_else(|| message_from_fetch(uid, &fetch));
    }
    Ok(found)
}

fn message_from_fetch(uid: u32, fetch: &Fetch) -> Option<FetchedMessage> {
    if fetch.uid != Some(uid) {
        return None;
    }
    Some(FetchedMessage {
        uid,
        flags: fetch.flags().map(|flag| flag_name(&flag)).collect(),
        raw: fetch.body()?.to_vec(),
    })
}

fn flag_name(flag: &Flag<'_>) -> String {
    match flag {
        Flag::Seen => "\\Seen".to_owned(),
        Flag::Answered => "\\Answered".to_owned(),
        Flag::Flagged => "\\Flagged".to_owned(),
        Flag::Deleted => "\\Deleted".to_owned(),
        Flag::Draft => "\\Draft".to_owned(),
        Flag::Recent => "\\Recent".to_owned(),
        Flag::MayCreate => "\\*".to_owned(),
        Flag::Custom(name) => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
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
}
