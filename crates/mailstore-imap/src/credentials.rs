use async_imap::{Authenticator, Client, Session};
use secrecy::{ExposeSecret, SecretString};

use crate::error::ImapError;
use crate::transport::ImapStream;

#[derive(Clone, Debug)]
pub enum Credentials {
    Password {
        username: String,
        password: SecretString,
    },
    OAuth2Bearer {
        username: String,
        access_token: SecretString,
    },
}

pub(crate) async fn sign_in(
    client: Client<ImapStream>,
    credentials: &Credentials,
) -> Result<Session<ImapStream>, ImapError> {
    let outcome = match credentials {
        Credentials::Password { username, password } => {
            client.login(username, password.expose_secret()).await
        }
        Credentials::OAuth2Bearer {
            username,
            access_token,
        } => {
            let authenticator = XOAuth2::new(username, access_token);
            client.authenticate("XOAUTH2", authenticator).await
        }
    };
    outcome.map_err(|(error, _client)| sign_in_error(error))
}

fn sign_in_error(error: async_imap::error::Error) -> ImapError {
    match error {
        async_imap::error::Error::No(text) | async_imap::error::Error::Bad(text) => {
            ImapError::AuthenticationFailed(text)
        }
        other => ImapError::from(other),
    }
}

struct XOAuth2 {
    response: String,
}

impl XOAuth2 {
    fn new(username: &str, access_token: &SecretString) -> Self {
        Self {
            response: format!(
                "user={username}\x01auth=Bearer {}\x01\x01",
                access_token.expose_secret()
            ),
        }
    }
}

impl Authenticator for XOAuth2 {
    type Response = String;

    fn process(&mut self, _challenge: &[u8]) -> String {
        std::mem::take(&mut self.response)
    }
}
