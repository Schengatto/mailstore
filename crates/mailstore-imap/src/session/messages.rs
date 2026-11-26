use async_imap::types::{Fetch, Flag};
use futures_util::TryStreamExt;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedMessage {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
}

impl ReadOnlySession {
    pub async fn search_uids(&mut self, range: UidRange) -> Result<Vec<u32>, ImapError> {
        let found = self.inner.uid_search(range.search_query()).await?;
        self.drain_unsolicited();
        let mut uids: Vec<u32> = found
            .into_iter()
            .filter(|uid| range.contains(*uid))
            .collect();
        uids.sort_unstable();
        Ok(uids)
    }

    pub async fn fetch_message(&mut self, uid: u32) -> Result<FetchedMessage, ImapError> {
        let responses = {
            let stream = self.inner.uid_fetch(uid.to_string(), FETCH_ITEMS).await?;
            stream.try_collect::<Vec<_>>().await?
        };
        self.drain_unsolicited();
        responses
            .iter()
            .find_map(|fetch| message_from_fetch(uid, fetch))
            .ok_or(ImapError::MissingBody(uid))
    }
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
}
