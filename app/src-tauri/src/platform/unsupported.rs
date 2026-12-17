use crate::platform::PlatformServices;
use std::io;
use std::path::{Path, PathBuf};

const UNSUPPORTED_MESSAGE: &str = "opening the system browser is not supported on this platform";

pub struct UnsupportedPlatform {
    app_data_dir: PathBuf,
}

impl UnsupportedPlatform {
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self { app_data_dir }
    }
}

impl PlatformServices for UnsupportedPlatform {
    fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }

    fn open_authorization_url(&self, _url: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            UNSUPPORTED_MESSAGE,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::UnsupportedPlatform;
    use crate::platform::PlatformServices;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    #[test]
    fn app_data_dir_returns_the_directory_given_at_construction() {
        let platform = UnsupportedPlatform::new(PathBuf::from("/home/someone/.local/share"));

        assert_eq!(
            platform.app_data_dir(),
            Path::new("/home/someone/.local/share")
        );
    }

    #[test]
    fn opening_an_authorization_url_is_unsupported_and_never_echoes_the_url() {
        let platform = UnsupportedPlatform::new(PathBuf::from("/home/someone"));

        let error = platform
            .open_authorization_url("https://example.test/?state=secret-state")
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Unsupported);
        assert!(!error.to_string().contains("secret-state"));
    }
}
