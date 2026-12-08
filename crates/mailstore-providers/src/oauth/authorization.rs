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

#[derive(Default)]
pub struct CallbackParameters {
    pub code: Option<SecretString>,
    pub state: Option<SecretString>,
    pub error: Option<String>,
}

impl fmt::Debug for CallbackParameters {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CallbackParameters")
            .field("has_code", &self.code.is_some())
            .field("has_state", &self.state.is_some())
            .field("has_error", &self.error.is_some())
            .finish()
    }
}
