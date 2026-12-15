use std::fmt;

use secrecy::SecretString;

use super::error::OAuthError;
use crate::catalog::{OAuthClientKind, OAuthEndpoints, Provider};

pub struct ClientRegistry {
    microsoft: Option<&'static str>,
    google: Option<(&'static str, &'static str)>,
}

impl ClientRegistry {
    pub fn from_build_environment() -> Self {
        Self::new(
            option_env!("MAILSTORE_OAUTH_MICROSOFT_CLIENT_ID"),
            option_env!("MAILSTORE_OAUTH_GOOGLE_CLIENT_ID"),
            option_env!("MAILSTORE_OAUTH_GOOGLE_CLIENT_SECRET"),
        )
    }

    pub fn new(
        microsoft_client_id: Option<&'static str>,
        google_client_id: Option<&'static str>,
        google_client_secret: Option<&'static str>,
    ) -> Self {
        let present = |value: Option<&'static str>| value.filter(|text| !text.is_empty());
        Self {
            microsoft: present(microsoft_client_id),
            google: present(google_client_id).zip(present(google_client_secret)),
        }
    }

    pub fn client_for(&self, provider: &Provider) -> Result<OAuthClient, OAuthError> {
        let endpoints = provider.oauth.as_ref().ok_or(OAuthError::OAuthNotOffered)?;
        let (client_id, client_secret) = match endpoints.client {
            OAuthClientKind::Microsoft => (self.microsoft, None),
            OAuthClientKind::Google => match self.google {
                Some((id, secret)) => (Some(id), Some(SecretString::from(secret))),
                None => (None, None),
            },
        };
        let client_id = client_id.ok_or(OAuthError::ClientNotConfigured(endpoints.client))?;
        Ok(OAuthClient {
            endpoints: endpoints.clone(),
            client_id,
            client_secret,
        })
    }
}

impl fmt::Debug for ClientRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClientRegistry")
            .field("microsoft_configured", &self.microsoft.is_some())
            .field("google_configured", &self.google.is_some())
            .finish()
    }
}

pub struct OAuthClient {
    endpoints: OAuthEndpoints,
    client_id: &'static str,
    client_secret: Option<SecretString>,
}

impl OAuthClient {
    pub fn kind(&self) -> OAuthClientKind {
        self.endpoints.client
    }

    pub fn endpoints(&self) -> &OAuthEndpoints {
        &self.endpoints
    }

    pub(crate) fn client_id(&self) -> &str {
        self.client_id
    }

    pub(crate) fn client_secret(&self) -> Option<&SecretString> {
        self.client_secret.as_ref()
    }
}

impl fmt::Debug for OAuthClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OAuthClient")
            .field("kind", &self.kind())
            .finish()
    }
}
