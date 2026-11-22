use std::path::Path;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use windows::WindowsPlatform;

pub trait PlatformServices {
    fn app_data_dir(&self) -> &Path;
}
