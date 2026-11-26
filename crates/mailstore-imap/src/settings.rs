use std::num::NonZeroU16;
use std::time::Duration;

use crate::trust::TlsTrust;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TlsMode {
    Tls,
    StartTls,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub host: String,
    pub port: NonZeroU16,
    pub tls_mode: TlsMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    pub handshake: Duration,
    pub inactivity: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            handshake: Duration::from_secs(15),
            inactivity: Duration::from_secs(30),
        }
    }
}

#[derive(Clone)]
pub struct ConnectionSettings {
    pub endpoint: ServerEndpoint,
    pub trust: TlsTrust,
    pub timeouts: Timeouts,
}
