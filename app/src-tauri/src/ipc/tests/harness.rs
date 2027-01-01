use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use mailstore_core::{SharedSession, SystemClock};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewWindow, WebviewWindowBuilder};
use tempfile::TempDir;

use crate::ipc::contract_builder;
use crate::ipc::dto::SyncProgressEvent;
use crate::new_shared_session;
use crate::state::app_state_in;
use crate::sync_events::SyncEventSink;

pub struct Harness {
    pub root: TempDir,
    _data_directory: TempDir,
    app: App<MockRuntime>,
    webview: WebviewWindow<MockRuntime>,
}

impl Harness {
    pub fn new() -> Self {
        Self::build(|app| SyncEventSink::emitting(app.handle().clone()))
    }

    pub fn recording_sync_events() -> (Self, Receiver<SyncProgressEvent>) {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        let harness = Self::build(move |_| {
            SyncEventSink::new(move |event| {
                let _ = sender.lock().unwrap().send(event);
            })
        });
        (harness, receiver)
    }

    fn build(make_sink: impl FnOnce(&App<MockRuntime>) -> SyncEventSink) -> Self {
        let data_directory = TempDir::new().unwrap();
        let session = new_shared_session().unwrap();
        let app = mock_builder()
            .manage(session)
            .invoke_handler(contract_builder::<MockRuntime>().invoke_handler())
            .build(mock_context(noop_assets()))
            .unwrap();
        app_state_in(data_directory.path()).unwrap().install(&app);
        app.manage(make_sink(&app));
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        Self {
            root: TempDir::new().unwrap(),
            _data_directory: data_directory,
            app,
            webview,
        }
    }

    pub fn session(&self) -> SharedSession<SystemClock> {
        Arc::clone(self.app.state::<SharedSession<SystemClock>>().inner())
    }

    pub fn root_path(&self) -> String {
        self.root.path().to_str().unwrap().to_owned()
    }

    pub fn call(&self, command: &str, arguments: Value) -> Result<Value, Value> {
        self.invoke(command, arguments)
            .map(|body| body.deserialize::<Value>().unwrap())
    }

    pub fn invoke(&self, command: &str, arguments: Value) -> Result<InvokeResponseBody, Value> {
        let request = InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: self.webview.url().unwrap(),
            body: InvokeBody::Json(arguments),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&self.webview, request)
    }

    pub fn create_plaintext_archive(&self) {
        let created = self.call(
            "archive_create",
            serde_json::json!({
                "root": self.root_path(),
                "protection": { "kind": "plaintext" },
            }),
        );
        assert_eq!(created, Ok(serde_json::json!({ "recoveryCode": null })));
    }

    pub fn create_account(&self) -> i64 {
        let account = self
            .call(
                "accounts_create",
                serde_json::json!({ "input": generic_account_input() }),
            )
            .unwrap();
        account["id"].as_i64().unwrap()
    }
}

pub fn error_of(code: &str) -> Value {
    json!({ "code": code })
}

pub fn unlocked_harness() -> Harness {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    harness
}

pub fn generic_account_input() -> Value {
    serde_json::json!({
        "providerId": "generic",
        "displayName": "Work",
        "username": "me@example.test",
        "password": "app-secret",
        "server": { "host": "imap.example.test", "port": 993, "security": "tls" },
    })
}

pub fn none_credential() -> Value {
    serde_json::json!({ "kind": "none" })
}
