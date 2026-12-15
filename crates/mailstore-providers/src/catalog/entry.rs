use std::collections::BTreeMap;
use std::num::NonZeroU16;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ipc", derive(serde::Serialize, specta::Type))]
#[cfg_attr(feature = "ipc", serde(rename_all(serialize = "camelCase")))]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Provider {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub domains: Vec<String>,
    pub imap: Option<ImapServer>,
    pub auth_methods: Vec<AuthMethod>,
    pub help_url: Option<String>,
    #[cfg_attr(feature = "ipc", serde(skip_serializing), specta(skip))]
    pub oauth: Option<OAuthEndpoints>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct OAuthEndpoints {
    pub client: OAuthClientKind,
    pub authorization_url: String,
    pub token_url: String,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub authorization_parameters: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum OAuthClientKind {
    #[serde(rename = "microsoft")]
    Microsoft,
    #[serde(rename = "google")]
    Google,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ipc", derive(serde::Serialize, specta::Type))]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ImapServer {
    pub host: String,
    pub port: NonZeroU16,
    pub security: TlsMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ipc", derive(serde::Serialize, specta::Type))]
pub enum TlsMode {
    #[serde(rename = "tls")]
    Tls,
    #[serde(rename = "starttls")]
    StartTls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(feature = "ipc", derive(serde::Serialize, specta::Type))]
pub enum AuthMethod {
    #[serde(rename = "password")]
    Password,
    #[serde(rename = "app_password")]
    AppPassword,
    #[serde(rename = "oauth2")]
    OAuth2,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogFile {
    #[serde(rename = "provider")]
    pub(crate) providers: Vec<Provider>,
}
