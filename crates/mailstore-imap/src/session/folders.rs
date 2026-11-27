use async_imap::imap_proto::{
    MailboxDatum, MailboxListData, NameAttribute, Response, ResponseCode, Status,
};

use super::ReadOnlySession;
use super::reply::quoted;
use crate::error::ImapError;

const STATUS_ITEMS: &str = "(MESSAGES UIDNEXT UIDVALIDITY)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub delimiter: Option<String>,
    pub selectable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderState {
    pub uid_validity: u32,
    pub uid_next: Option<u32>,
    pub exists: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderStatus {
    pub messages: u32,
    pub uid_validity: Option<u32>,
    pub uid_next: Option<u32>,
}

#[derive(Default)]
struct ExamineSnapshot {
    uid_validity: Option<u32>,
    uid_next: Option<u32>,
    exists: u32,
}

impl ExamineSnapshot {
    fn absorb(&mut self, response: &Response<'_>) {
        match response {
            Response::MailboxData(MailboxDatum::Exists(count)) => self.exists = *count,
            Response::Data {
                status: Status::Ok,
                outcome,
            } => self.absorb_code(outcome.code.as_ref()),
            _ => {}
        }
    }

    fn absorb_code(&mut self, code: Option<&ResponseCode<'_>>) {
        match code {
            Some(ResponseCode::UidValidity(validity)) => self.uid_validity = Some(*validity),
            Some(ResponseCode::UidNext(next)) => self.uid_next = Some(*next),
            _ => {}
        }
    }
}

impl ReadOnlySession {
    pub async fn list_folders(&mut self) -> Result<Vec<Folder>, ImapError> {
        let tag = self.inner.run_command("LIST \"\" *").await?;
        let mut folders = Vec::new();
        self.read_tagged_reply(&tag, |response| {
            if let Response::MailboxData(MailboxDatum::List(listed)) = response {
                folders.push(folder_from_list(listed));
            }
        })
        .await?;
        Ok(folders)
    }

    pub async fn examine(&mut self, folder: &str) -> Result<FolderState, ImapError> {
        let tag = self
            .inner
            .run_command(format!("EXAMINE {}", quoted(folder)?))
            .await?;
        let mut snapshot = ExamineSnapshot::default();
        self.read_tagged_reply(&tag, |response| snapshot.absorb(response))
            .await?;
        Ok(FolderState {
            uid_validity: snapshot.uid_validity.ok_or(ImapError::MissingUidValidity)?,
            uid_next: snapshot.uid_next,
            exists: snapshot.exists,
        })
    }

    pub async fn status(&mut self, folder: &str) -> Result<FolderStatus, ImapError> {
        let mailbox = self.inner.status(folder, STATUS_ITEMS).await?;
        self.drain_unsolicited();
        Ok(FolderStatus {
            messages: mailbox.exists,
            uid_validity: mailbox.uid_validity,
            uid_next: mailbox.uid_next,
        })
    }
}

fn folder_from_list(listed: &MailboxListData<'_>) -> Folder {
    Folder {
        name: listed.name.clone().into_owned(),
        delimiter: listed.delimiter.as_deref().map(str::to_owned),
        selectable: !listed.name_attributes.iter().any(is_unselectable),
    }
}

fn is_unselectable(attribute: &NameAttribute<'_>) -> bool {
    match attribute {
        NameAttribute::NoSelect => true,
        NameAttribute::Extension(extension) => extension.eq_ignore_ascii_case("\\NonExistent"),
        _ => false,
    }
}
