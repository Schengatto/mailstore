use super::UID_WINDOW;
use super::cancel::SyncCancel;
use super::classify::Stage;
use super::events::{
    FailureCode, FolderFailure, FolderFailureCode, FolderResult, SyncEvent, SyncObserver,
    SyncOutcome, SyncReport,
};
use super::folder::FolderPosition;
use super::halt::Halt;
use super::sink::{ArchiveSink, SinkError};
use crate::credentials::Credentials;
use crate::session::{Folder, ReadOnlySession};
use crate::settings::ConnectionSettings;

#[derive(Clone, Copy)]
pub struct SyncRequest<'a> {
    pub settings: &'a ConnectionSettings,
    pub credentials: &'a Credentials,
}

pub struct SyncEngine<'a, S, O> {
    request: SyncRequest<'a>,
    pub(super) sink: &'a mut S,
    pub(super) observer: &'a O,
    pub(super) cancel: SyncCancel,
    pub(super) report: SyncReport,
    pub(super) uid_window: usize,
}

impl<'a, S: ArchiveSink, O: SyncObserver> SyncEngine<'a, S, O> {
    pub fn new(
        request: SyncRequest<'a>,
        sink: &'a mut S,
        observer: &'a O,
        cancel: SyncCancel,
    ) -> Self {
        Self {
            request,
            sink,
            observer,
            cancel,
            report: SyncReport::default(),
            uid_window: UID_WINDOW,
        }
    }

    pub fn with_uid_window(mut self, uid_window: usize) -> Self {
        self.uid_window = uid_window.max(1);
        self
    }

    pub async fn run(mut self) -> SyncReport {
        self.emit(SyncEvent::Connecting);
        self.report.outcome = self.execute().await;
        self.emit(SyncEvent::Finished(self.report.clone()));
        self.report
    }

    pub(super) fn emit(&self, event: SyncEvent) {
        self.observer.on_event(event);
    }

    pub(super) fn sink_result<T>(&mut self, result: Result<T, SinkError>) -> Result<T, Halt> {
        result.map_err(|error| {
            self.report.archive_error = Some(error.to_string());
            Halt::Failed(FailureCode::Archive)
        })
    }

    async fn execute(&mut self) -> SyncOutcome {
        let mut session = match self.open_session().await {
            Ok(session) => session,
            Err(halt) => return halt.into(),
        };
        let result = self.sync_folders(&mut session).await;
        let usable = result
            .as_ref()
            .err()
            .is_none_or(Halt::leaves_session_usable);
        if usable && !self.cancel.dropped_a_command() {
            let _ = session.logout().await;
        }
        result.map_or_else(SyncOutcome::from, |()| SyncOutcome::Completed)
    }

    async fn open_session(&self) -> Result<ReadOnlySession, Halt> {
        let opening = ReadOnlySession::open(self.request.settings, self.request.credentials);
        self.cancel.guard_imap(Stage::Session, opening).await
    }

    async fn sync_folders(&mut self, session: &mut ReadOnlySession) -> Result<(), Halt> {
        let listed = self
            .cancel
            .guard_imap(Stage::Session, session.list_folders())
            .await?;
        let folders: Vec<_> = listed
            .into_iter()
            .filter(|folder| folder.selectable)
            .collect();
        self.emit(SyncEvent::FoldersListed {
            total: folders.len(),
        });
        for (index, folder) in folders.iter().enumerate() {
            if self.cancel.is_cancelled() {
                return Err(Halt::Cancelled { dropped: false });
            }
            let position = FolderPosition {
                index,
                total: folders.len(),
            };
            match self.sync_folder(session, folder, position).await {
                Err(Halt::FolderFailed(code)) => self.fail_folder(folder, code),
                outcome => outcome?,
            }
        }
        let synced = self.sink.mark_account_synced();
        self.sink_result(synced)
    }

    fn fail_folder(&mut self, folder: &Folder, code: FolderFailureCode) {
        self.report.folders_failed.push(FolderFailure {
            path: folder.name.clone(),
            code,
        });
        self.emit(SyncEvent::FolderFinished {
            path: folder.name.clone(),
            result: FolderResult::Failed(code),
        });
    }
}
