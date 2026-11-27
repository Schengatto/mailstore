use super::COMMIT_EVERY;
use super::sink::FolderCursor;

pub(super) struct Watermark {
    cursor: FolderCursor,
    processed_in_batch: usize,
}

impl Watermark {
    pub(super) fn new(cursor: FolderCursor) -> Self {
        Self {
            cursor,
            processed_in_batch: 0,
        }
    }

    pub(super) fn cursor(&self) -> &FolderCursor {
        &self.cursor
    }

    pub(super) fn advance_past(&mut self, uid: u32) {
        self.cursor.uid_next = uid.saturating_add(1);
        self.processed_in_batch += 1;
    }

    pub(super) fn batch_is_full(&self) -> bool {
        self.processed_in_batch >= COMMIT_EVERY
    }

    pub(super) fn has_open_batch(&self) -> bool {
        self.processed_in_batch > 0
    }

    pub(super) fn batch_committed(&mut self) {
        self.processed_in_batch = 0;
    }

    pub(super) fn finish_at(&mut self, uid_next: u32) {
        self.cursor.uid_next = uid_next;
    }
}

#[cfg(test)]
mod tests {
    use super::super::sink::FolderKey;
    use super::*;

    fn watermark_at(uid_next: u32) -> Watermark {
        Watermark::new(FolderCursor {
            folder: FolderKey(1),
            uid_validity: 7,
            uid_next,
        })
    }

    #[test]
    fn batch_is_full_after_commit_every_processed_uids() {
        let mut watermark = watermark_at(1);

        for uid in 1..50 {
            watermark.advance_past(uid);
        }
        assert!(!watermark.batch_is_full());

        watermark.advance_past(50);
        assert!(watermark.batch_is_full());
        assert_eq!(watermark.cursor().uid_next, 51);

        watermark.batch_committed();
        assert!(!watermark.batch_is_full());
        assert_eq!(watermark.cursor().uid_next, 51);
    }

    #[test]
    fn batch_is_open_between_the_first_processed_uid_and_the_commit() {
        let mut watermark = watermark_at(1);
        assert!(!watermark.has_open_batch());

        watermark.advance_past(1);
        assert!(watermark.has_open_batch());

        watermark.batch_committed();
        assert!(!watermark.has_open_batch());
    }

    #[test]
    fn finish_at_overrides_the_mark_and_keeps_the_validity() {
        let mut watermark = watermark_at(3);

        watermark.finish_at(120);

        assert_eq!(watermark.cursor().uid_next, 120);
        assert_eq!(watermark.cursor().uid_validity, 7);
    }
}
