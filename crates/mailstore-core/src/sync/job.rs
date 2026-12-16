use std::sync::Arc;

use mailstore_imap::{
    ConnectionSettings, Credentials, SyncEngine, SyncEvent, SyncObserver, SyncRequest, Timeouts,
};
use mailstore_providers::ProviderCatalog;
use mailstore_store::SystemWallClock;

use super::activity::ActivityObserver;
use super::credentials::resolve_credentials;
use super::lease::{LeaseState, SyncLease};
use super::leased_sink::LeasedSink;
use super::prepare::SyncAccount;
use super::summary::{RunEnd, SyncSummary};
use super::throttle::ThrottledObserver;
use crate::catalog_sink::{CatalogSink, SinkArchive};
use crate::clock::{Clock, SystemClock};
use crate::error::CoreError;
use crate::mime_analyzer::MimeAnalyzer;
use crate::remote::RemoteServices;
use crate::watchdog::{SharedSession, lock_recovering_poison};

pub struct SyncJob<C: Clock> {
    pub lease: SyncLease,
    pub account: SyncAccount,
    pub session: SharedSession<C>,
}

#[derive(Clone, Copy)]
pub struct SyncContext<'a> {
    pub remote: &'a RemoteServices,
    pub providers: &'a ProviderCatalog,
}

pub async fn run_sync<C: Clock>(
    job: SyncJob<C>,
    context: SyncContext<'_>,
    observer: &impl SyncObserver,
) -> SyncSummary {
    let summary = sync_account(&job, context, observer)
        .await
        .unwrap_or_else(SyncSummary::from_error);
    lock_recovering_poison(&job.session).end_sync(job.lease.id());
    summary
}

async fn sync_account<C: Clock>(
    job: &SyncJob<C>,
    context: SyncContext<'_>,
    observer: &impl SyncObserver,
) -> Result<SyncSummary, CoreError> {
    let lease = &job.lease;
    let credentials =
        resolve_credentials(&job.account, lease.account(), &job.session, context).await?;
    let settings = ConnectionSettings {
        endpoint: job.account.endpoint.clone(),
        trust: context.remote.imap_trust.clone(),
        timeouts: Timeouts::default(),
    };
    let observer = ActivityObserver::new(
        ThrottledObserver::new(BorrowedObserver(observer), SystemClock),
        SystemClock,
        Arc::clone(&job.session),
    );
    archive_from_server(lease, &settings, &credentials, &observer).await
}

async fn archive_from_server(
    lease: &SyncLease,
    settings: &ConnectionSettings,
    credentials: &Credentials,
    observer: &impl SyncObserver,
) -> Result<SyncSummary, CoreError> {
    let (catalog, blobs) = lease.open_store()?;
    let analyzer = MimeAnalyzer;
    let wall_clock = SystemWallClock;
    let archive = SinkArchive {
        catalog: &catalog,
        blobs: &blobs,
    };
    let catalog_sink = CatalogSink::new(archive, &analyzer, &wall_clock, lease.account());
    let mut sink = LeasedSink::new(lease, catalog_sink);
    let request = SyncRequest {
        settings,
        credentials,
    };
    let report = SyncEngine::new(request, &mut sink, observer, lease.cancel().clone())
        .run()
        .await;
    let end = RunEnd {
        sink_error: sink.into_error(),
        lease_revoked: lease.state() == LeaseState::Revoked,
    };
    Ok(SyncSummary::from_run(report, end))
}

struct BorrowedObserver<'o, O>(&'o O);

impl<O: SyncObserver> SyncObserver for BorrowedObserver<'_, O> {
    fn on_event(&self, event: SyncEvent) {
        self.0.on_event(event);
    }
}
