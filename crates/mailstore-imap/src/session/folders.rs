use async_imap::types::{Name, NameAttribute};
use futures_util::TryStreamExt;

use super::ReadOnlySession;
use crate::error::ImapError;

const LIST_REFERENCE: &str = "";
const LIST_PATTERN: &str = "*";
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

impl ReadOnlySession {
    pub async fn list_folders(&mut self) -> Result<Vec<Folder>, ImapError> {
        let names = {
            let stream = self
                .inner
                .list(Some(LIST_REFERENCE), Some(LIST_PATTERN))
                .await?;
            stream.try_collect::<Vec<_>>().await?
        };
        self.drain_unsolicited();
        Ok(names.iter().map(folder_from_name).collect())
    }

    pub async fn examine(&mut self, folder: &str) -> Result<FolderState, ImapError> {
        let mailbox = self.inner.examine(folder).await?;
        self.drain_unsolicited();
        let uid_validity = mailbox.uid_validity.ok_or(ImapError::MissingUidValidity)?;
        Ok(FolderState {
            uid_validity,
            uid_next: mailbox.uid_next,
            exists: mailbox.exists,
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

fn folder_from_name(name: &Name) -> Folder {
    Folder {
        name: name.name().to_owned(),
        delimiter: name.delimiter().map(str::to_owned),
        selectable: !name.attributes().iter().any(is_unselectable),
    }
}

fn is_unselectable(attribute: &NameAttribute<'_>) -> bool {
    match attribute {
        NameAttribute::NoSelect => true,
        NameAttribute::Extension(extension) => extension.eq_ignore_ascii_case("\\NonExistent"),
        _ => false,
    }
}
