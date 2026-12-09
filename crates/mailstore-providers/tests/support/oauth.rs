use std::net::SocketAddr;

use mailstore_oauth_fake::FakeAuthorizationServer;
use mailstore_providers::{ClientRegistry, OAuthClient, OAuthClientKind, ProviderCatalog, TokenClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const MICROSOFT_CLIENT_ID: &str = "test-microsoft-id";
pub const GOOGLE_CLIENT_ID: &str = "test-google-id";
pub const GOOGLE_CLIENT_SECRET: &str = "test-google-secret";

pub fn fake_catalog(server: &FakeAuthorizationServer, kind: OAuthClientKind) -> ProviderCatalog {
    catalog_at(&server.authorization_url(), &server.token_url(), kind)
}

pub fn catalog_at(
    authorization_url: &str,
    token_url: &str,
    kind: OAuthClientKind,
) -> ProviderCatalog {
    catalog_with_parameters(authorization_url, token_url, kind, "")
}

pub fn client_with_parameters(
    server: &FakeAuthorizationServer,
    kind: OAuthClientKind,
    parameters: &str,
) -> OAuthClient {
    let catalog =
        catalog_with_parameters(&server.authorization_url(), &server.token_url(), kind, parameters);
    client_from(&catalog)
}

fn catalog_with_parameters(
    authorization_url: &str,
    token_url: &str,
    kind: OAuthClientKind,
    parameters: &str,
) -> ProviderCatalog {
    let client = match kind {
        OAuthClientKind::Microsoft => "microsoft",
        OAuthClientKind::Google => "google",
    };
    let entry = format!(
        r#"[[provider]]
id = "fake"
display_name = "Fake Mail"
domains = ["fake.example"]
auth_methods = ["oauth2"]

[provider.imap]
host = "imap.fake.example"
port = 993
security = "tls"

[provider.oauth]
client = "{client}"
authorization_url = "{authorization_url}"
token_url = "{token_url}"
scopes = ["mail", "extra"]
{parameters}"#
    );
    ProviderCatalog::from_toml(&entry).unwrap()
}

pub fn client_for(server: &FakeAuthorizationServer, kind: OAuthClientKind) -> OAuthClient {
    client_from(&fake_catalog(server, kind))
}

pub fn client_at(
    authorization_url: &str,
    token_url: &str,
    kind: OAuthClientKind,
) -> OAuthClient {
    client_from(&catalog_at(authorization_url, token_url, kind))
}

pub fn token_client(server: &FakeAuthorizationServer) -> TokenClient {
    TokenClient::with_root_certificates(vec![server.ca_certificate()]).unwrap()
}

fn client_from(catalog: &ProviderCatalog) -> OAuthClient {
    ClientRegistry::new(
        Some(MICROSOFT_CLIENT_ID),
        Some(GOOGLE_CLIENT_ID),
        Some(GOOGLE_CLIENT_SECRET),
    )
    .client_for(catalog.by_id("fake").unwrap())
    .unwrap()
}

pub async fn send_raw(address: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let _ = stream.write_all(request.as_bytes()).await;
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response).await;
    String::from_utf8_lossy(&response).into_owned()
}
