use std::io;
use std::sync::Arc;

use mailstore_core::{CoreError, SharedSession, SystemClock};
use mailstore_vault::{VaultError, create_plaintext_vault};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

use super::{BINDINGS_RELATIVE_PATH, IpcError, bindings_path, contract_builder, render_bindings};
use crate::new_shared_session;

const ALL_ERRORS: [(IpcError, &str); 6] = [
    (IpcError::VaultLocked, "VaultLocked"),
    (IpcError::CredentialRequired, "CredentialRequired"),
    (IpcError::InvalidAttachmentName, "InvalidAttachmentName"),
    (IpcError::VaultUnavailable, "VaultUnavailable"),
    (IpcError::TempStorageFailed, "TempStorageFailed"),
    (IpcError::SessionUnavailable, "SessionUnavailable"),
];

fn app_with(session: &SharedSession<SystemClock>) -> App<MockRuntime> {
    mock_builder()
        .manage(Arc::clone(session))
        .invoke_handler(contract_builder::<MockRuntime>().invoke_handler())
        .build(mock_context(noop_assets()))
        .unwrap()
}

fn call_vault_status(session: &SharedSession<SystemClock>) -> Result<Value, Value> {
    let app = app_with(session);
    let webview: WebviewWindow<MockRuntime> =
        WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
    let request = InvokeRequest {
        cmd: "vault_status".into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "http://tauri.localhost".parse().unwrap(),
        body: InvokeBody::default(),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(&webview, request).map(|body| body.deserialize::<Value>().unwrap())
}

#[test]
fn core_errors_map_to_stable_codes() {
    let cases = [
        (CoreError::VaultLocked, IpcError::VaultLocked),
        (CoreError::CredentialRequired, IpcError::CredentialRequired),
        (
            CoreError::InvalidAttachmentName,
            IpcError::InvalidAttachmentName,
        ),
        (
            CoreError::Vault(VaultError::InvalidCredentials),
            IpcError::VaultUnavailable,
        ),
        (
            CoreError::TempStorage(io::Error::other("x")),
            IpcError::TempStorageFailed,
        ),
    ];

    for (core_error, expected) in cases {
        assert_eq!(IpcError::from(core_error), expected);
    }
}

#[test]
fn ipc_errors_serialize_as_code_only() {
    for (error, code) in ALL_ERRORS {
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            json!({ "code": code })
        );
    }
}

#[test]
fn vault_status_reports_locked_for_fresh_session() {
    let session = new_shared_session().unwrap();

    assert_eq!(call_vault_status(&session), Ok(json!({ "locked": true })));
}

#[test]
fn vault_status_reports_unlocked_after_unlock() {
    let session = new_shared_session().unwrap();
    let header = create_plaintext_vault().unwrap();
    session.lock().unwrap().unlock_plaintext(&header).unwrap();

    assert_eq!(call_vault_status(&session), Ok(json!({ "locked": false })));
}

#[test]
fn vault_status_returns_session_unavailable_when_mutex_poisoned() {
    let session = new_shared_session().unwrap();
    let poisoning_handle = Arc::clone(&session);
    let _ = std::thread::spawn(move || {
        let _guard = poisoning_handle.lock().unwrap();
        panic!("poison the session mutex");
    })
    .join();
    assert!(session.is_poisoned());

    assert_eq!(
        call_vault_status(&session),
        Err(json!({ "code": "SessionUnavailable" }))
    );
}

fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[test]
fn checked_in_bindings_match_rust_commands() {
    let checked_in = std::fs::read_to_string(bindings_path())
        .unwrap_or_else(|error| panic!("could not read {BINDINGS_RELATIVE_PATH}: {error}"));

    assert_eq!(
        normalize_line_endings(&checked_in),
        normalize_line_endings(&render_bindings().unwrap()),
        "app/ui/src/bindings.ts is stale: run `cargo bindings`"
    );
}

#[test]
fn rendered_bindings_expose_vault_status() {
    let rendered = render_bindings().unwrap();

    assert!(rendered.contains("vaultStatus"));
    assert!(rendered.contains("\"VaultLocked\""));
    assert!(rendered.contains("typedError<VaultStatus, IpcError>"));
    assert!(rendered.contains("{ status: \"ok\"; data: T }"));
    assert!(rendered.contains("{ status: \"error\"; error: E }"));
}
