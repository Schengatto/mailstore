use super::FolderWalk;
use crate::sync::engine::SyncEngine;
use crate::sync::events::{FolderResult, SyncEvent, SyncObserver};
use crate::sync::halt::Halt;
use crate::sync::sink::ArchiveSink;

impl<S: ArchiveSink, O: SyncObserver> SyncEngine<'_, S, O> {
    pub(super) fn commit_batch(&mut self, walk: &mut FolderWalk) -> Result<(), Halt> {
        let committed = self.sink.commit_batch(walk.watermark.cursor());
        self.sink_result(committed)?;
        walk.watermark.batch_committed();
        self.count_committed(walk);
        Ok(())
    }

    fn count_committed(&mut self, walk: &mut FolderWalk) {
        let messages = walk.uncommitted.len();
        for archived in walk.uncommitted.drain(..) {
            self.report.record(archived);
        }
        if messages > 0 {
            self.emit(SyncEvent::BatchCommitted {
                path: walk.path.clone(),
                messages,
            });
        }
    }

    pub(super) fn complete_folder(&mut self, walk: &mut FolderWalk) -> Result<(), Halt> {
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
