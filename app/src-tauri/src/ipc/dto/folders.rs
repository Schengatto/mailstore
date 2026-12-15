use mailstore_core::FolderId;
use mailstore_core::folders::FolderSummary;
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use super::Nullable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct FolderKey(#[specta(type = Number)] i64);

impl FolderKey {
    pub fn folder_id(&self) -> FolderId {
        FolderId::new(self.0)
    }
}

impl From<FolderId> for FolderKey {
    fn from(folder: FolderId) -> Self {
        Self(folder.get())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(transparent)]
pub struct MessageCount(#[specta(type = Number)] u64);

impl From<u64> for MessageCount {
    fn from(count: u64) -> Self {
        Self(count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: FolderKey,
    #[specta(type = Number)]
    pub account_id: i64,
    pub path: String,
    pub delimiter: String,
    pub display_name: Nullable<String>,
    pub parent_id: Nullable<FolderKey>,
}

impl From<FolderSummary> for Folder {
    fn from(summary: FolderSummary) -> Self {
        Self {
            id: summary.id.into(),
            account_id: summary.account.get(),
            path: summary.path,
            delimiter: summary.delimiter,
            display_name: summary.display_name,
            parent_id: summary.parent.map(FolderKey::from),
        }
    }
}
