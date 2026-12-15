mod form;
mod response;
mod transport;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use rustls::ClientConfig;
use rustls::pki_types::CertificateDer;
use secrecy::SecretString;

use super::authorization::AuthorizationCode;
use super::client_ids::OAuthClient;
use super::error::OAuthError;
use super::pkce::PkceVerifier;

const TOKEN_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub struct CodeGrant<'a> {
    pub code: AuthorizationCode,
    pub redirect_uri: &'a str,
    pub verifier: &'a PkceVerifier,
}

#[derive(Clone)]
pub struct TokenClient {
    tls: Arc<ClientConfig>,
    timeout: Duration,
}

impl TokenClient {
    pub fn web_pki() -> Result<Self, OAuthError> {
        transport::web_pki_config().map(Self::new)
    }

    pub fn with_root_certificates(
        certificates: Vec<CertificateDer<'static>>,
    ) -> Result<Self, OAuthError> {
        transport::config_trusting(certificates).map(Self::new)
    }

    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    pub async fn exchange_code(
        &self,
        client: &OAuthClient,
        grant: CodeGrant<'_>,
    ) -> Result<TokenSet, OAuthError> {
        let body = form::exchange(client, &grant.code, grant.redirect_uri, grant.verifier);
        self.post(client, body).await
    }

    pub async fn refresh(
        &self,
        client: &OAuthClient,
        refresh_token: &SecretString,
    ) -> Result<TokenSet, OAuthError> {
        let body = form::refresh(client, refresh_token);
        self.post(client, body).await
    }

    fn new(tls: Arc<ClientConfig>) -> Self {
        Self {
            tls,
            timeout: TOKEN_REQUEST_TIMEOUT,
        }
    }

    async fn post(&self, client: &OAuthClient, body: String) -> Result<TokenSet, OAuthError> {
        let token_url = &client.endpoints().token_url;
        let reply = transport::post_form(&self.tls, token_url, body, self.timeout).await?;
        response::parse(&reply)
    }
}

impl fmt::Debug for TokenClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TokenClient")
            .field("timeout", &self.timeout)
            .finish()
    }
}

#[non_exhaustive]
pub struct TokenSet {
    pub access_token: SecretString,
    pub refresh_token: Option<SecretString>,
    pub expires_in: Option<Duration>,
    pub scope: Option<String>,
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TokenSet")
            .field("has_refresh_token", &self.refresh_token.is_some())
            .field("expires_in", &self.expires_in)
            .finish_non_exhaustive()
    }
}
