use crate::platform::PlatformServices;
use std::path::{Path, PathBuf};

pub struct WindowsPlatform {
    app_data_dir: PathBuf,
}

impl WindowsPlatform {
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self { app_data_dir }
    }
}

impl PlatformServices for WindowsPlatform {
    fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }
}

#[cfg(test)]
mod tests {
    use super::WindowsPlatform;
    use crate::platform::PlatformServices;
    use std::path::{Path, PathBuf};

    #[test]
    fn app_data_dir_returns_the_directory_given_at_construction() {
        let platform =
            WindowsPlatform::new(PathBuf::from(r"C:\Users\someone\AppData\Roaming\MailStore"));
        assert_eq!(
            platform.app_data_dir(),
            Path::new(r"C:\Users\someone\AppData\Roaming\MailStore")
        );
    }
}
