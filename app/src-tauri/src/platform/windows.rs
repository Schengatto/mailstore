use crate::platform::PlatformServices;
use std::io;
use std::path::{Path, PathBuf};

const REQUIRED_URL_PREFIX: &str = "https://";
const BROWSER_OPEN_FAILURE_MESSAGE: &str = "system browser could not be opened";

pub struct WindowsPlatform {
    app_data_dir: PathBuf,
}

impl WindowsPlatform {
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self { app_data_dir }
    }
}

fn ensure_https(url: &str) -> io::Result<()> {
    if url.starts_with(REQUIRED_URL_PREFIX) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "authorization url must use https",
    ))
}

impl PlatformServices for WindowsPlatform {
    fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }

    fn open_authorization_url(&self, url: &str) -> io::Result<()> {
        ensure_https(url)?;
        tauri_plugin_opener::open_url(url, None::<&str>)
            .map_err(|_| io::Error::other(BROWSER_OPEN_FAILURE_MESSAGE))
    }
}

#[cfg(test)]
mod tests {
    use super::WindowsPlatform;
    use crate::platform::PlatformServices;
    use std::io::ErrorKind;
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

    #[test]
    fn refuses_non_https_url() {
        let platform = WindowsPlatform::new(PathBuf::from(r"C:\Users\someone"));
        for url in [
            "http://example.test/",
            "file:///C:/Windows/notepad.exe",
            "ms-settings:",
        ] {
            let error = platform.open_authorization_url(url).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput, "{url}");
        }
    }

    #[test]
    fn refusal_message_never_contains_the_url() {
        let platform = WindowsPlatform::new(PathBuf::from(r"C:\Users\someone"));
        let error = platform
            .open_authorization_url("http://example.test/?state=secret-state")
            .unwrap_err();
        assert!(!error.to_string().contains("secret-state"));
    }
}
