use std::fmt::Display;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mailstore_core::{
    CoreError, IdleTimeout, SharedSession, SystemClock, TempAttachments, VaultSession,
    lock_shared_session, spawn_idle_watchdog,
};
use tauri::RunEvent;

pub mod ipc;
pub mod platform;
mod state;
mod sync_events;

const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(5);
const STALE_TEMP_GRACE: Duration = Duration::from_secs(60);

fn sweep_stale_attachments() {
    if let Err(error) = TempAttachments::sweep_stale(&std::env::temp_dir(), STALE_TEMP_GRACE) {
        eprintln!("could not remove stale temporary attachments: {error}");
    }
}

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
    sweep_stale_attachments();
    let session = new_shared_session()
        .unwrap_or_else(|error| exit_with_error("error while preparing MailStore", error));
    if let Err(error) = spawn_idle_watchdog(&session, IDLE_CHECK_INTERVAL) {
        exit_with_error("error while starting the idle watchdog", error);
    }
    let bindings = ipc::bindings_builder();
    let app = tauri::Builder::default()
        .invoke_handler(bindings.invoke_handler())
        .manage(Arc::clone(&session))
        .setup(move |app| {
            bindings.mount_events(app);
            state::manage_app_state(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|error| exit_with_error("error while running MailStore", error));
    app.run(move |_, event| lock_on_exit(&session, &event));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mailstore_vault::create_plaintext_vault;

    #[test]
    fn exit_event_locks_the_session_and_removes_temp_files() {
        let session = new_shared_session().unwrap();
        let header = create_plaintext_vault().unwrap();
        let attachment = {
            let mut guard = session.lock().unwrap();
            guard.unlock_plaintext(&header).unwrap();
            let path = guard.temp_attachment_path("report.pdf").unwrap();
            std::fs::write(&path, b"attachment").unwrap();
            path
        };

        lock_on_exit(&session, &RunEvent::Exit);

        assert!(session.lock().unwrap().is_locked());
        assert!(!attachment.parent().unwrap().exists());
    }
}
