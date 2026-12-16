use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use mailstore_store::{
    Catalog, CatalogKey, FolderId, FolderMark, MessageDigest, MessageMetadata, MessageRef,
    MessageText, NewAccount, NewMessage,
};

const MARK: FolderMark = FolderMark {
    uid_validity: 1,
    uid_next: 2,
};

#[cfg(test)]
fn seed_folder(catalog: &Catalog<'_>) -> FolderId {
    let account = catalog
        .add_account(&NewAccount {
            provider_id: "generic",
            display_name: "Work",
            kind: "imap",
            host: "imap.example.test",
            port: 993,
            use_tls: true,
            username: "user@example.test",
        })
        .unwrap();
    catalog.folder_record(account, "INBOX", "/").unwrap().id
}

fn digest(seed: u8) -> MessageDigest {
    MessageDigest::from_bytes([seed; 32])
}

#[cfg(test)]
fn write_message(catalog: &Catalog<'_>, folder: FolderId, seed: u8, hold: Duration) {
    let message_ref = MessageRef {
        digest: digest(seed),
        length: 10,
    };
    let metadata = MessageMetadata::default();
    let text = MessageText::default();
    let batch = catalog.begin_batch().unwrap();
    batch
        .record_message(&NewMessage {
            message_ref: &message_ref,
            metadata: &metadata,
            text: &text,
            indexed_at: 0,
        })
        .unwrap();
    thread::sleep(hold);
    batch.commit(folder, MARK).unwrap();
}

#[test]
fn second_writer_waits_for_open_batch() {
    let root = tempfile::tempdir().unwrap();
    let first = Catalog::create(root.path(), CatalogKey::Plaintext).unwrap();
    let folder = seed_folder(&first);
    let second = Catalog::open(root.path(), CatalogKey::Plaintext).unwrap();
    let (opened_sender, opened_receiver) = mpsc::channel();

    let holder = thread::spawn(move || {
        let message_ref = MessageRef {
            digest: digest(1),
            length: 10,
        };
        let metadata = MessageMetadata::default();
        let text = MessageText::default();
        let batch = first.begin_batch().unwrap();
        opened_sender.send(()).unwrap();
        batch
            .record_message(&NewMessage {
                message_ref: &message_ref,
                metadata: &metadata,
                text: &text,
                indexed_at: 0,
            })
            .unwrap();
        thread::sleep(Duration::from_millis(300));
        batch.commit(folder, MARK).unwrap();
    });
    opened_receiver.recv().unwrap();

    write_message(&second, folder, 2, Duration::ZERO);
    holder.join().unwrap();

    let batch = second.begin_batch().unwrap();
    assert!(batch.message_id(&digest(1)).unwrap().is_some());
    assert!(batch.message_id(&digest(2)).unwrap().is_some());
}
