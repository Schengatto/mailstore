use crate::catalog::writes::tests::{
    message_ref, new_catalog, place, seed_account, text_with_body,
};
use crate::catalog::{
    Catalog, FolderId, FolderMark, MessageMetadata, MessageRowId, NewMessage, SummaryPage,
};

mod purge;
mod read;

pub(super) struct Seed<'a> {
    pub number: u8,
    pub sent_at: Option<i64>,
    pub to: &'a [&'a str],
    pub cc: &'a [&'a str],
}

impl Seed<'_> {
    pub(super) fn dated(number: u8, sent_at: Option<i64>) -> Self {
        Self {
            number,
            sent_at,
            to: &[],
            cc: &[],
        }
    }
}

pub(super) fn add_message(
    catalog: &Catalog<'_>,
    folders: &[(FolderId, u32)],
    seed: &Seed<'_>,
) -> MessageRowId {
    let batch = catalog.begin_batch().unwrap();
    let reference = message_ref(seed.number, 10 + u64::from(seed.number));
    let metadata = MessageMetadata {
        message_id: Some(format!("<{}@example.test>", seed.number)),
        to_addresses: seed
            .to
            .iter()
            .map(|address| (*address).to_owned())
            .collect(),
        cc_addresses: seed
            .cc
            .iter()
            .map(|address| (*address).to_owned())
            .collect(),
        sent_at: seed.sent_at,
        has_attachments: true,
    };
    let text = text_with_body("body");
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: &reference,
            metadata: &metadata,
            text: &text,
            indexed_at: 7,
        })
        .unwrap();
    for (folder, uid) in folders {
        place(&batch, recorded.id, *folder, (*uid, 1));
    }
    let (last_folder, last_uid) = folders[folders.len() - 1];
    batch
        .commit(
            last_folder,
            FolderMark {
                uid_validity: 1,
                uid_next: last_uid + 1,
            },
        )
        .unwrap();
    recorded.id
}

pub(super) fn ids(page: &SummaryPage) -> Vec<MessageRowId> {
    page.messages.iter().map(|summary| summary.id).collect()
}

pub(super) fn folder_with_account(catalog: &Catalog<'_>, paths: &[&str]) -> Vec<FolderId> {
    let account = seed_account(catalog);
    paths
        .iter()
        .map(|path| catalog.folder_record(account, path, "/").unwrap().id)
        .collect()
}

pub(super) fn single_folder_catalog() -> (tempfile::TempDir, Catalog<'static>, FolderId) {
    let (root, catalog) = new_catalog();
    let folder = folder_with_account(&catalog, &["INBOX"])[0];
    (root, catalog, folder)
}
