use std::fmt;

use secrecy::{ExposeSecret, SecretString};
use url::Url;

use super::client_ids::OAuthClient;
use super::error::OAuthError;
use super::pkce::{AuthorizationState, PkceVerifier};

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

pub struct AuthorizationUrl(Url);

impl AuthorizationUrl {
    pub fn build(
        client: &OAuthClient,
        redirect_uri: &str,
        state: &AuthorizationState,
        verifier: &PkceVerifier,
    ) -> Result<Self, OAuthError> {
        let endpoints = client.endpoints();
        let mut url = Url::parse(&endpoints.authorization_url)
            .map_err(|_| OAuthError::InvalidEndpoint)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", client.client_id())
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", &endpoints.scopes.join(" "))
            .append_pair("state", state.expose())
            .append_pair("code_challenge", &verifier.challenge())
            .append_pair("code_challenge_method", "S256")
            .extend_pairs(&endpoints.authorization_parameters);
        Ok(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for AuthorizationUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthorizationUrl")
            .field("scheme", &self.0.scheme())
            .field("host", &self.0.host_str().unwrap_or_default())
            .finish()
    }
}
