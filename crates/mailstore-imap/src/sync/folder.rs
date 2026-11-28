use super::classify::Stage;
use super::engine::SyncEngine;
use super::events::{FolderResult, SkippedMessage, SyncEvent, SyncObserver};
use super::halt::Halt;
use super::sink::{ArchiveSink, Archived, FolderCursor, FolderKey};
use super::uids::{UidPlan, UidWindow, plan_uids, resume_point};
use super::watermark::Watermark;
use crate::session::{Folder, FolderState, ReadOnlySession};

pub(super) struct FolderPosition {
    pub(super) index: usize,
    pub(super) total: usize,
}

struct FolderWalk {
    path: String,
    state: FolderState,
    window: UidWindow,
    uids: Vec<u32>,
    done_before: usize,
    watermark: Watermark,
    uncommitted: Vec<Archived>,
}

impl FolderWalk {
    fn new(folder: &Folder, key: FolderKey, state: FolderState, window: UidWindow) -> Self {
        Self {
            path: folder.name.clone(),
            state,
            window,
            uids: Vec::new(),
            done_before: 0,
            watermark: Watermark::new(FolderCursor {
                folder: key,
                uid_validity: state.uid_validity,
                uid_next: window.low,
            }),
            uncommitted: Vec::new(),
        }
    }
}

impl<S: ArchiveSink, O: SyncObserver> SyncEngine<'_, S, O> {
    pub(super) async fn sync_folder(
        &mut self,
        session: &mut ReadOnlySession,
        folder: &Folder,
        position: FolderPosition,
    ) -> Result<(), Halt> {
        let stored = self.sink.folder_cursor(folder);
        let stored = self.sink_result(stored)?;
        let state = self
            .cancel
            .guard_imap(Stage::Folder, session.examine(&folder.name))
            .await?;
        let window = UidWindow {
            low: resume_point(&stored, &state),
            size: self.uid_window,
        };
        let plan = plan_uids(session, &self.cancel, &state, window).await?;
        self.emit(SyncEvent::FolderStarted {
            path: folder.name.clone(),
            index: position.index,
            total_folders: position.total,
            new_messages: plan.uids.len(),
        });
        let mut walk = FolderWalk::new(folder, stored.folder, state, window);
        let final_mark = self.archive_windows(session, &mut walk, plan).await?;
        walk.watermark.finish_at(final_mark);
        self.complete_folder(&mut walk)
    }

    async fn archive_windows(
        &mut self,
        session: &mut ReadOnlySession,
        walk: &mut FolderWalk,
        mut plan: UidPlan,
    ) -> Result<u32, Halt> {
        loop {
            walk.uids = plan.uids;
            self.archive_uids(session, walk).await?;
            let Some(next_low) = plan.next_low else {
                return Ok(plan.final_mark);
            };
            if walk.watermark.has_open_batch() {
                self.commit_batch(walk)?;
            }
            walk.window.low = next_low;
            plan = plan_uids(session, &self.cancel, &walk.state, walk.window).await?;
        }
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
            self.commit_batch(walk)?;
        }
        walked
    }

    async fn walk_uids(
        &mut self,
        session: &mut ReadOnlySession,
        walk: &mut FolderWalk,
    ) -> Result<(), Halt> {
        let uids = std::mem::take(&mut walk.uids);
        let total = walk.done_before + uids.len();
        for (position, uid) in uids.iter().enumerate() {
            self.process_uid(session, walk, *uid).await?;
            self.emit(SyncEvent::MessageProgress {
                path: walk.path.clone(),
                done: walk.done_before + position + 1,
                total,
            });
            if walk.watermark.batch_is_full() {
                self.commit_batch(walk)?;
            }
        }
        walk.done_before = total;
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
                let archived = self.sink.archive_message(walk.watermark.cursor(), &message);
                walk.uncommitted.push(self.sink_result(archived)?);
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

    fn commit_batch(&mut self, walk: &mut FolderWalk) -> Result<(), Halt> {
        let committed = self.sink.commit_batch(walk.watermark.cursor());
        self.sink_result(committed)?;
        walk.watermark.batch_committed();
        self.count_committed(walk);
        Ok(())
    }

    fn count_committed(&mut self, walk: &mut FolderWalk) {
        for archived in walk.uncommitted.drain(..) {
            self.report.record(archived);
        }
    }

    fn complete_folder(&mut self, walk: &mut FolderWalk) -> Result<(), Halt> {
        let completed = self.sink.complete_folder(walk.watermark.cursor());
        self.sink_result(completed)?;
        self.count_committed(walk);
        self.report.folders_completed += 1;
        self.emit(SyncEvent::FolderFinished {
            path: walk.path.clone(),
            result: FolderResult::Completed,
        });
        Ok(())
    }
}
