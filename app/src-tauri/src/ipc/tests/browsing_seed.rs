use std::path::Path;

use mailstore_core::{AccountId, MessageDigest};
use mailstore_store::{
    Catalog, CatalogBatch, CatalogKey, FolderId, FolderMark, MessageMetadata, MessageRef,
    MessageText, NewMessage, NewPlacement,
};

pub struct SeededFolder {
    pub folder_id: i64,
    pub message_ids: Vec<i64>,
}

pub struct SeedMessage {
    pub subject: &'static str,
    pub sent_at: i64,
}

pub fn seed_folder(
    root: &Path,
    account_id: i64,
    path: &str,
    messages: &[SeedMessage],
) -> SeededFolder {
    let catalog = Catalog::open(root, CatalogKey::Plaintext).unwrap();
    let folder = catalog
        .folder_record(AccountId::new(account_id), path, "/")
        .unwrap()
        .id;
    let batch = catalog.begin_batch().unwrap();
    let message_ids = messages
        .iter()
        .enumerate()
        .map(|(position, message)| record_seed_message(&batch, folder, position, message))
        .collect();
    let mark = FolderMark {
        uid_validity: 1,
        uid_next: 100,
    };
    batch.commit(folder, mark).unwrap();
    SeededFolder {
        folder_id: folder.get(),
        message_ids,
    }
}

fn digest_seed(folder_id: i64, position: usize) -> u8 {
    (folder_id * 16 + position as i64 + 1) as u8
}

fn record_seed_message(
    batch: &CatalogBatch<'_>,
    folder: FolderId,
    position: usize,
    message: &SeedMessage,
) -> i64 {
    let seed = digest_seed(folder.get(), position);
    let message_ref = MessageRef {
        digest: MessageDigest::from_bytes([seed; 32]),
        length: 1,
    };
    let metadata = MessageMetadata {
        sent_at: Some(message.sent_at),
        ..MessageMetadata::default()
    };
    let text = MessageText {
        subject: message.subject.to_owned(),
        ..MessageText::default()
    };
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: &message_ref,
            metadata: &metadata,
            text: &text,
            indexed_at: 0,
        })
        .unwrap();
    batch
        .record_placement(&NewPlacement {
            message: recorded.id,
            folder,
            uid: u32::from(seed),
            uid_validity: 1,
            flags: &[],
            fetched_at: 0,
        })
        .unwrap();
    recorded.id.get()
}
