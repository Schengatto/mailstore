use std::path::Path;
use std::sync::Arc;

use crate::state::SharedPlatform;

#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
mod unsupported;

#[cfg(windows)]
pub use windows::WindowsPlatform;

#[cfg(not(windows))]
pub use unsupported::UnsupportedPlatform;

pub trait PlatformServices {
    fn app_data_dir(&self) -> &Path;

    fn open_authorization_url(&self, url: &str) -> std::io::Result<()>;
}

#[cfg(windows)]
pub fn platform_in(directory: &Path) -> SharedPlatform {
    Arc::new(WindowsPlatform::new(directory.to_path_buf()))
}

#[cfg(not(windows))]
pub fn platform_in(directory: &Path) -> SharedPlatform {
    Arc::new(UnsupportedPlatform::new(directory.to_path_buf()))
}
