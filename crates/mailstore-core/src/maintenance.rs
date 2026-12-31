use mailstore_store::archive_usage;
use mailstore_vault::VaultMode;

use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;
use crate::rebuild_extractor::{REBUILD_ALLOWANCE, RebuildExtractor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveStats {
    pub accounts: u64,
    pub folders: u64,
    pub messages: u64,
    pub placements: u64,
    pub catalog_bytes: u64,
    pub blob_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntegrityReport {
    pub ok: bool,
    pub problems: u32,
}

pub fn stats(access: &ArchiveAccess<'_>) -> Result<ArchiveStats, CoreError> {
    let counts = access.catalog()?.counts()?;
    let usage = archive_usage(access.root())?;
    Ok(ArchiveStats {
        accounts: counts.accounts,
        folders: counts.folders,
        messages: counts.messages,
        placements: counts.placements,
        catalog_bytes: usage.catalog_bytes,
        blob_bytes: usage.blob_bytes,
    })
}

pub fn integrity(access: &ArchiveAccess<'_>) -> Result<IntegrityReport, CoreError> {
    let encrypted = access.header().mode() == VaultMode::Encrypted;
    let outcome = access.catalog()?.check_integrity(encrypted)?;
    Ok(IntegrityReport {
        ok: outcome.problems == 0,
        problems: outcome.problems,
    })
}

pub fn vacuum(access: &ArchiveAccess<'_>) -> Result<(), CoreError> {
    access.ensure_no_sync()?;
    access.ensure_writable()?;
    access.catalog()?.vacuum()?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RebuildSummary {
    pub indexed: u32,
    pub fallbacks: u32,
    pub failures: u32,
}

pub fn rebuild_search(access: &ArchiveAccess<'_>) -> Result<RebuildSummary, CoreError> {
    access.ensure_no_sync()?;
    access.ensure_writable()?;
    let extractor = RebuildExtractor::new(REBUILD_ALLOWANCE);
    let report = access
        .catalog()?
        .search()
        .rebuild(&access.blobs(), &extractor)?;
    Ok(RebuildSummary {
        indexed: saturating_count(report.indexed),
        fallbacks: saturating_count(report.fallbacks),
        failures: saturating_count(report.failures.len()),
    })
}

fn saturating_count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}
