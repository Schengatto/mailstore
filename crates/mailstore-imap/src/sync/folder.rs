use super::engine::SyncEngine;
use super::events::{FolderResult, SyncEvent, SyncObserver};
use super::halt::Halt;
use super::sink::{ArchiveSink, FolderCursor};
use super::uids::plan_uids;
use super::watermark::Watermark;
use crate::session::{Folder, ReadOnlySession};

pub(super) struct FolderPosition {
    pub(super) index: usize,
    pub(super) total: usize,
}

struct FolderWalk {
    path: String,
    uids: Vec<u32>,
    watermark: Watermark,
}

impl<S: ArchiveSink, O: SyncObserver> SyncEngine<'_, S, O> {
    pub(super) async fn sync_folder(
        &mut self,
        session: &mut ReadOnlySession,
        folder: &Folder,
        position: FolderPosition,
    ) -> Result<(), Halt> {
        let stored = self.sink.folder_cursor(folder)?;
        let state = self
            .cancel
            .guard_imap(session.examine(&folder.name))
            .await?;
        let plan = plan_uids(session, &self.cancel, &stored, &state).await?;
        self.emit(SyncEvent::FolderStarted {
            path: folder.name.clone(),
            index: position.index,
            total_folders: position.total,
            new_messages: plan.uids.len(),
        });
        let mut walk = FolderWalk {
            path: folder.name.clone(),
            uids: plan.uids,
            watermark: Watermark::new(FolderCursor {
                folder: stored.folder,
                uid_validity: state.uid_validity,
                uid_next: plan.low,
            }),
        };
        self.archive_uids(session, &mut walk).await?;
        walk.watermark.finish_at(plan.final_mark);
        self.complete_folder(&walk)
    }

    async fn archive_uids(
        &mut self,
        session: &mut ReadOnlySession,
        walk: &mut FolderWalk,
    ) -> Result<(), Halt> {
        let walked = self.walk_uids(session, walk).await;
        if matches!(walked, Err(Halt::Cancelled { .. })) && walk.watermark.has_open_batch() {
            self.sink.commit_batch(walk.watermark.cursor())?;
            walk.watermark.batch_committed();
        }
        walked
    }

    async fn walk_uids(
        &mut self,
        session: &mut ReadOnlySession,
        walk: &mut FolderWalk,
    ) -> Result<(), Halt> {
        for (position, uid) in walk.uids.iter().enumerate() {
            let message = self.cancel.guard_imap(session.fetch_message(*uid)).await?;
            let archived = self
                .sink
                .archive_message(walk.watermark.cursor(), &message)?;
            self.report.record(archived);
            walk.watermark.advance_past(*uid);
            self.emit(SyncEvent::MessageProgress {
                path: walk.path.clone(),
                done: position + 1,
                total: walk.uids.len(),
            });
            if walk.watermark.batch_is_full() {
                self.sink.commit_batch(walk.watermark.cursor())?;
                walk.watermark.batch_committed();
            }
        }
        Ok(())
    }

    fn complete_folder(&mut self, walk: &FolderWalk) -> Result<(), Halt> {
        self.sink.complete_folder(walk.watermark.cursor())?;
        self.report.folders_completed += 1;
        self.emit(SyncEvent::FolderFinished {
            path: walk.path.clone(),
            result: FolderResult::Completed,
        });
        Ok(())
    }
}
