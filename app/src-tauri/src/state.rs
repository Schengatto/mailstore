use std::path::Path;
use std::sync::Arc;

use mailstore_core::{CoreError, DeviceId, LockOwner, RemoteServices};
use mailstore_providers::{CatalogError, ProviderCatalog};
use mailstore_store::StoreError;
use tauri::{App, Manager, Runtime};

use crate::platform::PlatformServices;

const DEVICE_ID_FILE: &str = "device-id";

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error("could not resolve the application data directory: {0}")]
    DataDirectoryUnknown(tauri::Error),
    #[error("could not prepare the application data directory: {0}")]
    DataDirectoryUnavailable(#[from] std::io::Error),
    #[error("could not load the device identity: {0}")]
    DeviceIdentity(#[from] StoreError),
    #[error("the embedded provider catalog is invalid: {0}")]
    ProviderCatalog(#[from] CatalogError),
    #[error("could not prepare the remote services: {0}")]
    RemoteServices(#[from] CoreError),
}

pub type SharedPlatform = Arc<dyn PlatformServices + Send + Sync>;

#[derive(Clone)]
pub struct AppState {
    pub providers: Arc<ProviderCatalog>,
    pub owner: LockOwner,
    pub remote: Arc<RemoteServices>,
    pub platform: SharedPlatform,
}

impl AppState {
    pub fn install<R: Runtime>(self, manager: &impl Manager<R>) {
        manager.manage(Arc::clone(&self.providers));
        manager.manage(self.owner);
        manager.manage(self);
    }
}

#[cfg(windows)]
fn platform_in(directory: &Path) -> SharedPlatform {
    Arc::new(crate::platform::WindowsPlatform::new(
        directory.to_path_buf(),
    ))
}

pub fn app_state_in(directory: &Path) -> Result<AppState, StateError> {
    std::fs::create_dir_all(directory)?;
    let device_id = DeviceId::load_or_create(&directory.join(DEVICE_ID_FILE))?;
    Ok(AppState {
        providers: Arc::new(ProviderCatalog::embedded()?),
        owner: LockOwner::current(device_id),
        remote: Arc::new(RemoteServices::production()?),
        platform: platform_in(directory),
    })
}

pub fn manage_app_state<R: Runtime>(app: &App<R>) -> Result<(), StateError> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(StateError::DataDirectoryUnknown)?;
    app_state_in(&directory)?.install(app);
    Ok(())
}
