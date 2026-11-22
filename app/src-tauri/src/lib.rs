use std::fmt::Display;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mailstore_core::{
    CoreError, IdleTimeout, SharedSession, SystemClock, TempAttachments, VaultSession,
    lock_shared_session, spawn_idle_watchdog,
};
use tauri::RunEvent;

pub mod platform;

const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(5);

fn new_shared_session() -> Result<SharedSession<SystemClock>, CoreError> {
    let attachments = TempAttachments::in_os_temp_dir()?;
    let session = VaultSession::new(SystemClock, IdleTimeout::default(), attachments);
    Ok(Arc::new(Mutex::new(session)))
}

fn exit_with_error(context: &str, error: impl Display) -> ! {
    eprintln!("{context}: {error}");
    std::process::exit(1)
}

fn lock_on_exit(session: &SharedSession<SystemClock>, event: &RunEvent) {
    if matches!(event, RunEvent::Exit)
        && let Err(error) = lock_shared_session(session)
    {
        eprintln!("could not clear temporary attachments: {error}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let session = new_shared_session()
        .unwrap_or_else(|error| exit_with_error("error while preparing MailStore", error));
    if let Err(error) = spawn_idle_watchdog(&session, IDLE_CHECK_INTERVAL) {
        exit_with_error("error while starting the idle watchdog", error);
    }
    let app = tauri::Builder::default()
        .manage(Arc::clone(&session))
        .build(tauri::generate_context!())
        .unwrap_or_else(|error| exit_with_error("error while running MailStore", error));
    app.run(move |_, event| lock_on_exit(&session, &event));
}
