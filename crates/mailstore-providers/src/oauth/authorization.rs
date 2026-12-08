use std::fmt;

use secrecy::{ExposeSecret, SecretString};

pub struct AuthorizationCode(pub(crate) SecretString);

impl AuthorizationCode {
    pub(crate) fn expose(&self) -> &str {
        self.0.expose_secret()
    }
}

impl fmt::Debug for AuthorizationCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AuthorizationCode")
    }
}
