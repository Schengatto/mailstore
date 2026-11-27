use super::classify::Stage;
use super::engine::SyncEngine;
use super::events::{
    FolderFailure, FolderFailureCode, FolderResult, SkippedMessage, SyncEvent, SyncObserver,
};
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
            .guard_imap(Stage::Folder, session.examine(&folder.name))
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
        let keeps_work = walked
            .as_ref()
            .err()
            .is_some_and(Halt::keeps_processed_work);
        if keeps_work && walk.watermark.has_open_batch() {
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
        let uids = std::mem::take(&mut walk.uids);
        for (position, uid) in uids.iter().enumerate() {
            self.process_uid(session, walk, *uid).await?;
            self.emit(SyncEvent::MessageProgress {
                path: walk.path.clone(),
                done: position + 1,
                total: uids.len(),
            });
            if walk.watermark.batch_is_full() {
                self.sink.commit_batch(walk.watermark.cursor())?;
                walk.watermark.batch_committed();
            }
        }
        Ok(())
    }

    async fn process_uid(
        &mut self,
        session: &mut ReadOnlySession,
        walk: &mut FolderWalk,
        uid: u32,
    ) -> Result<(), Halt> {
        let fetched = self
            .cancel
            .guard_imap(Stage::Fetch, session.fetch_message(uid))
            .await;
        match fetched {
            Ok(message) => {
                let archived = self
                    .sink
                    .archive_message(walk.watermark.cursor(), &message)?;
                self.report.record(archived);
                walk.watermark.advance_past(uid);
            }
            Err(Halt::MessageSkipped(reason)) => {
                self.report.skipped_messages.push(SkippedMessage {
                    path: walk.path.clone(),
                    uid,
                    reason,
                });
                walk.watermark.hold_at(uid);
            }
            Err(halt) => return Err(halt),
        }
        Ok(())
    }

    pub(super) fn fail_folder(&mut self, folder: &Folder, code: FolderFailureCode) {
        self.report.folders_failed.push(FolderFailure {
            path: folder.name.clone(),
            code,
        });
        self.emit(SyncEvent::FolderFinished {
            path: folder.name.clone(),
            result: FolderResult::Failed(code),
        });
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
