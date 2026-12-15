#[derive(Debug, thiserror::Error)]
pub enum FakeError {
    #[error("fake authorization server I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("test certificate generation failed: {0}")]
    Certificate(#[from] rcgen::Error),
    #[error("fake authorization server TLS configuration failed: {0}")]
    Tls(#[from] rustls::Error),
}
