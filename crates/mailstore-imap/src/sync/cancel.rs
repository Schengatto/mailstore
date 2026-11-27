use std::future::Future;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio_util::sync::CancellationToken;

use super::classify::Stage;
use super::halt::Halt;
use crate::error::ImapError;

#[derive(Clone, Debug, Default)]
pub struct SyncCancel {
    token: CancellationToken,
    command_dropped: Arc<AtomicBool>,
}

impl SyncCancel {
    pub(super) fn dropped_a_command(&self) -> bool {
        self.command_dropped.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.token.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    pub(crate) async fn until_cancelled<F: Future>(&self, work: F) -> Option<F::Output> {
        tokio::select! {
            biased;
            () = self.token.cancelled() => None,
            output = work => Some(output),
        }
    }

    pub(super) async fn guard_imap<T>(
        &self,
        stage: Stage,
        work: impl Future<Output = Result<T, ImapError>>,
    ) -> Result<T, Halt> {
        if self.is_cancelled() {
            return Err(Halt::Cancelled { dropped: false });
        }
        match self.until_cancelled(work).await {
            None => {
                self.command_dropped.swap(true, Ordering::AcqRel);
                Err(Halt::Cancelled { dropped: true })
            }
            Some(result) => result.map_err(|error| Halt::imap(&error, stage)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;

    use super::*;

    #[tokio::test]
    async fn work_completes_while_not_cancelled() {
        let cancel = SyncCancel::default();

        assert_eq!(cancel.until_cancelled(async { 7 }).await, Some(7));
    }

    #[tokio::test]
    async fn cancel_interrupts_pending_work() {
        let cancel = SyncCancel::default();
        cancel.cancel();

        assert!(cancel.is_cancelled());
        assert_eq!(cancel.until_cancelled(pending::<u8>()).await, None);
    }

    #[tokio::test]
    async fn guard_maps_cancel_and_imap_errors_to_halts() {
        let cancel = SyncCancel::default();
        let failed = cancel
            .guard_imap(Stage::Session, async { Err::<(), _>(ImapError::Timeout) })
            .await;
        cancel.cancel();
        let stopped = cancel
            .guard_imap(Stage::Session, async { Ok::<(), ImapError>(()) })
            .await;

        assert!(matches!(failed, Err(Halt::Failed(_))));
        assert!(matches!(stopped, Err(Halt::Cancelled { dropped: false })));
        assert!(!cancel.dropped_a_command());
    }

    #[tokio::test]
    async fn guard_reports_a_dropped_command_when_cancel_lands_mid_flight() {
        let cancel = SyncCancel::default();

        let (stopped, ()) = tokio::join!(
            cancel.guard_imap(Stage::Session, pending::<Result<(), ImapError>>()),
            async { cancel.cancel() }
        );

        assert!(matches!(stopped, Err(Halt::Cancelled { dropped: true })));
        assert!(cancel.dropped_a_command());
    }
}
