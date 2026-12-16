use rusqlite::OptionalExtension;

use super::Catalog;
use super::migrations::catalog_error;
use super::writes::{FolderId, MessageRowId};
use crate::digest::MessageDigest;
use crate::error::StoreError;

impl Catalog<'_> {
    pub fn message_row_id(
        &self,
        digest: &MessageDigest,
    ) -> Result<Option<MessageRowId>, StoreError> {
        self.connection()
            .query_row(
                "SELECT id FROM messages WHERE digest = ?1",
                [digest.as_bytes().as_slice()],
                |row| row.get(0).map(MessageRowId),
            )
            .optional()
            .map_err(catalog_error)
    }

    pub fn placement_exists(
        &self,
        message: MessageRowId,
        folder: FolderId,
        uid: u32,
    ) -> Result<bool, StoreError> {
        self.connection()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM placements WHERE message_id = ?1 AND folder_id = ?2 AND uid = ?3)",
                rusqlite::params![message.get(), folder.get(), uid],
                |row| row.get(0),
            )
            .map_err(catalog_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::writes::tests::{message_ref, place, record, seed_folder, text_with_body};

    #[test]
    fn message_row_id_is_none_after_the_batch_is_dropped() {
        let (_root, catalog) = crate::catalog::writes::tests::new_catalog();
        let reference = message_ref(1, 10);
        let batch = catalog.begin_batch().unwrap();
        record(&batch, &reference, &text_with_body("body"));
        drop(batch);

        assert_eq!(catalog.message_row_id(&reference.digest).unwrap(), None);
    }

    #[test]
    fn committed_message_and_placement_are_visible_to_plain_reads() {
        let (_root, catalog) = crate::catalog::writes::tests::new_catalog();
        let folder = seed_folder(&catalog, "INBOX");
        let reference = message_ref(2, 10);
        let batch = catalog.begin_batch().unwrap();
        let recorded = record(&batch, &reference, &text_with_body("body"));
        place(&batch, recorded.id, folder, (5, 1));
        batch
            .commit(
                folder,
                crate::catalog::FolderMark {
                    uid_validity: 1,
                    uid_next: 6,
                },
            )
            .unwrap();

        assert_eq!(
            catalog.message_row_id(&reference.digest).unwrap(),
            Some(recorded.id)
        );
        assert!(catalog.placement_exists(recorded.id, folder, 5).unwrap());
        assert!(!catalog.placement_exists(recorded.id, folder, 6).unwrap());
    }
}
