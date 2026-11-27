#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountId(pub(crate) i64);

impl AccountId {
    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderId(pub(crate) i64);

impl FolderId {
    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewAccount<'a> {
    pub provider_id: &'a str,
    pub display_name: &'a str,
    pub kind: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub use_tls: bool,
    pub username: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderMark {
    pub uid_validity: u32,
    pub uid_next: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderRecord {
    pub id: FolderId,
    pub mark: FolderMark,
}
