use std::io;
use std::path::Path;

use mailstore_core::{CoreError, ImapFailure, InputField as CoreField, LockOwner, RecordFailure};
use mailstore_providers::{OAuthClientKind, OAuthError};
use mailstore_store::{ArchiveLock, DeviceId, StoreError, SystemWallClock};
use mailstore_vault::VaultError;
use serde_json::{Value, json};

use crate::ipc::IpcError;
use crate::ipc::error::{InputField, LockHolderView};

const UNIT_ERRORS: [(IpcError, &str); 40] = [
    (IpcError::VaultLocked, "VaultLocked"),
    (IpcError::CredentialRequired, "CredentialRequired"),
    (IpcError::InvalidAttachmentName, "InvalidAttachmentName"),
    (IpcError::NoArchiveOpen, "NoArchiveOpen"),
    (IpcError::InvalidCredentials, "InvalidCredentials"),
    (IpcError::NotEncrypted, "NotEncrypted"),
    (IpcError::UnknownProvider, "UnknownProvider"),
    (IpcError::AccountNotFound, "AccountNotFound"),
    (IpcError::FolderNotFound, "FolderNotFound"),
    (IpcError::MessageNotFound, "MessageNotFound"),
    (IpcError::MessageUnparsable, "MessageUnparsable"),
    (IpcError::AttachmentNotFound, "AttachmentNotFound"),
    (IpcError::AttachmentTooLarge, "AttachmentTooLarge"),
    (IpcError::ArchiveUnavailable, "ArchiveUnavailable"),
    (IpcError::ArchiveNotEmpty, "ArchiveNotEmpty"),
    (IpcError::ArchiveNotFound, "ArchiveNotFound"),
    (
        IpcError::EncryptionDowngradeBlocked,
        "EncryptionDowngradeBlocked",
    ),
    (
        IpcError::KnownArchivesUnavailable,
        "KnownArchivesUnavailable",
    ),
    (IpcError::ArchiveLockLost, "ArchiveLockLost"),
    (IpcError::ArchiveTooNew, "ArchiveTooNew"),
    (IpcError::ArchiveCorrupt, "ArchiveCorrupt"),
    (IpcError::VaultUnavailable, "VaultUnavailable"),
    (IpcError::StorageFailed, "StorageFailed"),
    (IpcError::TempStorageFailed, "TempStorageFailed"),
    (IpcError::SessionUnavailable, "SessionUnavailable"),
    (IpcError::ReauthorizationRequired, "ReauthorizationRequired"),
    (IpcError::OAuthFailed, "OAuthFailed"),
    (IpcError::OAuthCancelled, "OAuthCancelled"),
    (IpcError::OAuthOffline, "OAuthOffline"),
    (IpcError::OAuthNotConfigured, "OAuthNotConfigured"),
    (
        IpcError::OAuthRefreshTokenMissing,
        "OAuthRefreshTokenMissing",
    ),
    (IpcError::OAuthIdentityRejected, "OAuthIdentityRejected"),
    (IpcError::SyncAlreadyRunning, "SyncAlreadyRunning"),
    (IpcError::SyncInProgress, "SyncInProgress"),
    (IpcError::ImapConnectionFailed, "ImapConnectionFailed"),
    (IpcError::ImapTlsFailed, "ImapTlsFailed"),
    (
        IpcError::ImapAuthenticationFailed,
        "ImapAuthenticationFailed",
    ),
    (IpcError::ImapTimeout, "ImapTimeout"),
    (IpcError::ImapProtocolError, "ImapProtocolError"),
    (IpcError::SyncInternal, "SyncInternal"),
];

#[expect(
    clippy::too_many_lines,
    reason = "one arm per error code keeps the match exhaustive"
)]
fn code_of(error: &IpcError) -> &'static str {
    match error {
        IpcError::VaultLocked => "VaultLocked",
        IpcError::CredentialRequired => "CredentialRequired",
        IpcError::InvalidAttachmentName => "InvalidAttachmentName",
        IpcError::NoArchiveOpen => "NoArchiveOpen",
        IpcError::InvalidInput { .. } => "InvalidInput",
        IpcError::InvalidCredentials => "InvalidCredentials",
        IpcError::NotEncrypted => "NotEncrypted",
        IpcError::UnknownProvider => "UnknownProvider",
        IpcError::AccountNotFound => "AccountNotFound",
        IpcError::FolderNotFound => "FolderNotFound",
        IpcError::MessageNotFound => "MessageNotFound",
        IpcError::MessageUnparsable => "MessageUnparsable",
        IpcError::AttachmentNotFound => "AttachmentNotFound",
        IpcError::AttachmentTooLarge => "AttachmentTooLarge",
        IpcError::ArchiveUnavailable => "ArchiveUnavailable",
        IpcError::ArchiveNotEmpty => "ArchiveNotEmpty",
        IpcError::ArchiveNotFound => "ArchiveNotFound",
        IpcError::EncryptionDowngradeBlocked => "EncryptionDowngradeBlocked",
        IpcError::KnownArchivesUnavailable => "KnownArchivesUnavailable",
        IpcError::ArchiveInUse { .. } => "ArchiveInUse",
        IpcError::ArchiveLockLost => "ArchiveLockLost",
        IpcError::ArchiveTooNew => "ArchiveTooNew",
        IpcError::ArchiveCorrupt => "ArchiveCorrupt",
        IpcError::VaultUnavailable => "VaultUnavailable",
        IpcError::StorageFailed => "StorageFailed",
        IpcError::TempStorageFailed => "TempStorageFailed",
        IpcError::SessionUnavailable => "SessionUnavailable",
        IpcError::ReauthorizationRequired => "ReauthorizationRequired",
        IpcError::OAuthFailed => "OAuthFailed",
        IpcError::OAuthCancelled => "OAuthCancelled",
        IpcError::OAuthOffline => "OAuthOffline",
        IpcError::OAuthNotConfigured => "OAuthNotConfigured",
        IpcError::OAuthRefreshTokenMissing => "OAuthRefreshTokenMissing",
        IpcError::OAuthIdentityRejected => "OAuthIdentityRejected",
        IpcError::SyncAlreadyRunning => "SyncAlreadyRunning",
        IpcError::SyncInProgress => "SyncInProgress",
        IpcError::ImapConnectionFailed => "ImapConnectionFailed",
        IpcError::ImapTlsFailed => "ImapTlsFailed",
        IpcError::ImapAuthenticationFailed => "ImapAuthenticationFailed",
        IpcError::ImapTimeout => "ImapTimeout",
        IpcError::ImapProtocolError => "ImapProtocolError",
        IpcError::SyncInternal => "SyncInternal",
    }
}

fn lock_owner(pid: u32) -> LockOwner {
    LockOwner::new(DeviceId::generate().unwrap(), pid)
}

fn in_use_error(root: &Path) -> StoreError {
    let _held = ArchiveLock::acquire(root, lock_owner(4242), SystemWallClock).unwrap();
    ArchiveLock::acquire(root, lock_owner(4343), SystemWallClock)
        .err()
        .unwrap()
}

fn assert_maps(error: impl Into<IpcError>, expected: &IpcError) {
    assert_eq!(&error.into(), expected);
}

#[test]
fn every_variant_serializes_to_its_code_and_documented_keys() {
    for (error, code) in UNIT_ERRORS {
        assert_eq!(code_of(&error), code);
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({ "code": code })
        );
    }
    let invalid_input = IpcError::InvalidInput {
        field: InputField::Port,
    };
    assert_eq!(code_of(&invalid_input), "InvalidInput");
    assert_eq!(
        serde_json::to_value(&invalid_input).unwrap(),
        json!({ "code": "InvalidInput", "field": "Port" })
    );
}

#[test]
fn archive_in_use_serializes_holder_view_and_stale_flag() {
    let root = tempfile::tempdir().unwrap();
    let error = IpcError::from(in_use_error(root.path()));

    let value: Value = serde_json::to_value(&error).unwrap();

    assert_eq!(code_of(&error), "ArchiveInUse");
    assert_eq!(value["code"], "ArchiveInUse");
    assert_eq!(value["stale"], false);
    assert_eq!(value["holder"]["pid"], 4242);
    assert_eq!(value["holder"]["readable"], true);
    assert!(value["holder"]["heartbeatAtMs"].as_u64().unwrap() > 0);
    assert_eq!(value["holder"]["deviceId"].as_str().unwrap().len(), 32);
    assert_eq!(value.as_object().unwrap().len(), 3);
    assert_eq!(value["holder"].as_object().unwrap().len(), 4);
}

#[test]
fn unreadable_lock_holder_has_no_identity() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(".lock"), b"garbage").unwrap();
    let error = ArchiveLock::acquire(root.path(), lock_owner(1), SystemWallClock)
        .err()
        .unwrap();

    let StoreError::ArchiveInUse { holder, .. } = error else {
        panic!("expected ArchiveInUse");
    };
    let view = LockHolderView::from(holder.as_ref());

    assert!(!view.readable);
    assert_eq!(view.device_id, None);
    assert_eq!(view.pid, None);
}

#[test]
fn core_errors_map_to_ipc_codes() {
    assert_maps(CoreError::VaultLocked, &IpcError::VaultLocked);
    assert_maps(CoreError::CredentialRequired, &IpcError::CredentialRequired);
    assert_maps(
        CoreError::InvalidAttachmentName,
        &IpcError::InvalidAttachmentName,
    );
    assert_maps(CoreError::NoArchiveOpen, &IpcError::NoArchiveOpen);
    assert_maps(CoreError::ArchiveNotEmpty, &IpcError::ArchiveNotEmpty);
    assert_maps(CoreError::UnknownProvider, &IpcError::UnknownProvider);
    assert_maps(CoreError::AccountNotFound, &IpcError::AccountNotFound);
    assert_maps(
        CoreError::TempStorage(io::Error::other("x")),
        &IpcError::TempStorageFailed,
    );
    assert_maps(
        CoreError::InvalidInput(CoreField::Host),
        &IpcError::InvalidInput {
            field: InputField::Host,
        },
    );
    assert_maps(
        CoreError::ReauthorizationRequired,
        &IpcError::ReauthorizationRequired,
    );
    assert_maps(
        CoreError::OAuth(OAuthError::InvalidGrant),
        &IpcError::OAuthFailed,
    );
    assert_maps(
        CoreError::OAuthRefreshTokenMissing,
        &IpcError::OAuthRefreshTokenMissing,
    );
    assert_maps(
        CoreError::OAuthIdentityRejected,
        &IpcError::OAuthIdentityRejected,
    );
    assert_maps(CoreError::SyncAlreadyRunning, &IpcError::SyncAlreadyRunning);
    assert_maps(CoreError::SyncInProgress, &IpcError::SyncInProgress);
}

#[test]
fn pinning_errors_map_to_ipc_codes() {
    assert_maps(
        CoreError::EncryptionDowngradeBlocked,
        &IpcError::EncryptionDowngradeBlocked,
    );
    assert_maps(
        CoreError::KnownArchivesUnavailable(RecordFailure::Corrupt),
        &IpcError::KnownArchivesUnavailable,
    );
}

#[test]
fn message_errors_map_to_ipc_codes() {
    assert_maps(CoreError::MessageUnparsable, &IpcError::MessageUnparsable);
    assert_maps(CoreError::AttachmentNotFound, &IpcError::AttachmentNotFound);
    assert_maps(CoreError::AttachmentTooLarge, &IpcError::AttachmentTooLarge);
}

#[test]
fn oauth_errors_map_to_their_codes() {
    let unreachable = || io::Error::from(io::ErrorKind::ConnectionRefused);
    let cases = [
        (OAuthError::AccessDenied, IpcError::OAuthCancelled),
        (OAuthError::CallbackTimeout, IpcError::OAuthCancelled),
        (
            OAuthError::TokenEndpointUnreachable(unreachable()),
            IpcError::OAuthOffline,
        ),
        (
            OAuthError::ClientNotConfigured(OAuthClientKind::Google),
            IpcError::OAuthNotConfigured,
        ),
        (OAuthError::TokenEndpointTimeout, IpcError::OAuthFailed),
        (OAuthError::InvalidGrant, IpcError::OAuthFailed),
        (OAuthError::StateMismatch, IpcError::OAuthFailed),
    ];

    for (error, expected) in cases {
        assert_maps(CoreError::OAuth(error), &expected);
    }
}

#[test]
fn imap_failures_map_to_their_codes() {
    let pairs = [
        (ImapFailure::Connection, IpcError::ImapConnectionFailed),
        (ImapFailure::Tls, IpcError::ImapTlsFailed),
        (
            ImapFailure::Authentication,
            IpcError::ImapAuthenticationFailed,
        ),
        (ImapFailure::Timeout, IpcError::ImapTimeout),
        (ImapFailure::Protocol, IpcError::ImapProtocolError),
        (ImapFailure::Internal, IpcError::SyncInternal),
    ];

    for (failure, expected) in pairs {
        assert_maps(CoreError::Imap(failure), &expected);
    }
}

#[test]
fn core_errors_wrapping_store_and_vault_errors_map_like_their_source() {
    assert_maps(
        CoreError::Vault(VaultError::InvalidCredentials),
        &IpcError::InvalidCredentials,
    );
    assert_maps(
        CoreError::Store(StoreError::Vault(VaultError::InvalidCredentials)),
        &IpcError::InvalidCredentials,
    );
    assert_maps(
        CoreError::Store(StoreError::VaultMissing),
        &IpcError::ArchiveNotFound,
    );
    assert_maps(
        CoreError::Store(StoreError::ArchiveUnavailable),
        &IpcError::ArchiveUnavailable,
    );
}

#[test]
fn store_errors_map_to_ipc_codes() {
    let too_new = StoreError::CatalogTooNew {
        found: 9,
        supported: 1,
    };
    let cases = [
        (StoreError::ArchiveUnavailable, IpcError::ArchiveUnavailable),
        (StoreError::VaultExists, IpcError::ArchiveNotEmpty),
        (StoreError::CatalogExists, IpcError::ArchiveNotEmpty),
        (StoreError::VaultMissing, IpcError::ArchiveNotFound),
        (StoreError::CatalogMissing, IpcError::ArchiveNotFound),
        (StoreError::ArchiveLockLost, IpcError::ArchiveLockLost),
        (too_new, IpcError::ArchiveTooNew),
        (StoreError::UnexpectedEntry, IpcError::ArchiveCorrupt),
        (StoreError::DigestMismatch, IpcError::ArchiveCorrupt),
        (StoreError::CatalogKeyRejected, IpcError::ArchiveCorrupt),
        (StoreError::CatalogUnencrypted, IpcError::ArchiveCorrupt),
        (StoreError::Tombstones("x".into()), IpcError::ArchiveCorrupt),
        (
            StoreError::Io(io::Error::other("x")),
            IpcError::StorageFailed,
        ),
        (StoreError::Catalog("x".into()), IpcError::StorageFailed),
        (
            StoreError::Vault(VaultError::InvalidCredentials),
            IpcError::InvalidCredentials,
        ),
    ];

    for (store_error, expected) in cases {
        assert_maps(store_error, &expected);
    }
}

#[test]
fn vault_errors_map_to_ipc_codes() {
    let password = IpcError::InvalidInput {
        field: InputField::Password,
    };
    let recovery_code = IpcError::InvalidInput {
        field: InputField::RecoveryCode,
    };
    let corrupt = IpcError::ArchiveCorrupt;
    let cases = [
        (VaultError::EmptyPassword, password),
        (VaultError::MalformedRecoveryCode, recovery_code),
        (VaultError::InvalidCredentials, IpcError::InvalidCredentials),
        (VaultError::NotEncrypted, IpcError::NotEncrypted),
        (VaultError::UnsupportedVersion(9), IpcError::ArchiveTooNew),
        (VaultError::MalformedHeader("x".into()), corrupt.clone()),
        (VaultError::KdfParamsOutOfBounds, corrupt.clone()),
        (VaultError::BlobCorrupted, corrupt.clone()),
        (VaultError::BlobTruncated, corrupt.clone()),
        (VaultError::UnsupportedBlobVersion(9), corrupt.clone()),
        (VaultError::BlobTooLarge, corrupt),
        (VaultError::RandomUnavailable, IpcError::VaultUnavailable),
        (VaultError::KeyDerivation, IpcError::VaultUnavailable),
        (VaultError::EncryptionFailed, IpcError::VaultUnavailable),
        (
            VaultError::HeaderSerialization("x".into()),
            IpcError::StorageFailed,
        ),
    ];

    for (vault_error, expected) in cases {
        assert_maps(vault_error, &expected);
    }
}

#[test]
fn input_field_mirror_matches_core_names() {
    let fields = [
        (CoreField::Root, InputField::Root),
        (CoreField::Credential, InputField::Credential),
        (CoreField::Password, InputField::Password),
        (CoreField::RecoveryCode, InputField::RecoveryCode),
        (CoreField::Email, InputField::Email),
        (CoreField::ProviderId, InputField::ProviderId),
        (CoreField::DisplayName, InputField::DisplayName),
        (CoreField::Username, InputField::Username),
        (CoreField::Server, InputField::Server),
        (CoreField::Host, InputField::Host),
        (CoreField::Port, InputField::Port),
        (CoreField::AuthMethod, InputField::AuthMethod),
        (CoreField::SettingValue, InputField::SettingValue),
        (CoreField::Takeover, InputField::Takeover),
        (CoreField::PageLimit, InputField::PageLimit),
        (CoreField::Cursor, InputField::Cursor),
        (CoreField::FolderName, InputField::FolderName),
        (CoreField::Query, InputField::Query),
    ];

    for (core_field, mirrored) in fields {
        assert_eq!(InputField::from(core_field), mirrored);
        let serialized = serde_json::to_value(mirrored).unwrap();
        assert_eq!(serialized, json!(format!("{core_field:?}")));
    }
}

#[test]
fn serialized_errors_never_contain_input_details() {
    let detail = "C:\\Users\\alice\\vault imap.example.org alice@example.org";
    let errors = [
        IpcError::from(CoreError::TempStorage(io::Error::other(detail))),
        IpcError::from(StoreError::Io(io::Error::other(detail))),
        IpcError::from(StoreError::Catalog(detail.into())),
        IpcError::from(StoreError::Tombstones(detail.into())),
        IpcError::from(VaultError::MalformedHeader(detail.into())),
    ];

    for error in errors {
        let serialized = serde_json::to_string(&error).unwrap();
        for fragment in ["alice", "example.org", "Users", "vault imap"] {
            assert!(!serialized.contains(fragment), "{serialized}");
        }
    }
}
