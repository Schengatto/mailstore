use mailstore_core::maintenance::{self, IntegrityReport as CoreIntegrityReport, RebuildSummary};
use mailstore_core::{Clock, VaultSession};
use mailstore_vault::VaultMode;
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use super::Nullable;

#[derive(Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CredentialInput {
    None,
    Password { password: String },
    RecoveryCode { code: String },
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveOpenInput {
    pub root: String,
    pub credential: CredentialInput,
    pub confirm_takeover: bool,
}

#[derive(Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProtectionInput {
    Password { password: String },
    Plaintext,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CreatedArchive {
    pub recovery_code: Nullable<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInfo {
    pub encrypted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub locked: bool,
    pub archive: Nullable<ArchiveInfo>,
}

impl VaultStatus {
    pub fn of<C: Clock>(session: &VaultSession<C>) -> Self {
        Self {
            locked: session.is_locked(),
            archive: session.remembered().map(|remembered| ArchiveInfo {
                encrypted: remembered.mode() == VaultMode::Encrypted,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveStats {
    #[specta(type = Number)]
    pub accounts: u64,
    #[specta(type = Number)]
    pub folders: u64,
    #[specta(type = Number)]
    pub messages: u64,
    #[specta(type = Number)]
    pub placements: u64,
    #[specta(type = Number)]
    pub catalog_bytes: u64,
    #[specta(type = Number)]
    pub blob_bytes: u64,
}

impl From<maintenance::ArchiveStats> for ArchiveStats {
    fn from(stats: maintenance::ArchiveStats) -> Self {
        Self {
            accounts: stats.accounts,
            folders: stats.folders,
            messages: stats.messages,
            placements: stats.placements,
            catalog_bytes: stats.catalog_bytes,
            blob_bytes: stats.blob_bytes,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReport {
    pub ok: bool,
    pub problems: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RebuildSummaryView {
    pub indexed: u32,
    pub fallbacks: u32,
    pub failures: u32,
}

impl From<RebuildSummary> for RebuildSummaryView {
    fn from(summary: RebuildSummary) -> Self {
        Self {
            indexed: summary.indexed,
            fallbacks: summary.fallbacks,
            failures: summary.failures,
        }
    }
}

impl From<CoreIntegrityReport> for IntegrityReport {
    fn from(report: CoreIntegrityReport) -> Self {
        Self {
            ok: report.ok,
            problems: report.problems,
        }
    }
}
