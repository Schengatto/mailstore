use std::error::Error;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::header::{ACCEPT, CONNECTION, CONTENT_TYPE, HOST};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;
use url::Url;

use crate::oauth::error::OAuthError;

const MAX_RESPONSE_BYTES: usize = 64 * 1024;

pub(super) struct Reply {
    pub status: u16,
    pub body: Bytes,
}

#[derive(Debug)]
struct Target {
    server_name: ServerName<'static>,
    host: String,
    port: u16,
    host_header: String,
    path: String,
}

struct DriverGuard(JoinHandle<()>);

impl Drop for DriverGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) fn web_pki_config() -> Result<Arc<ClientConfig>, OAuthError> {
    config_from_roots(RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    })
}

pub(super) fn config_trusting(
    certificates: Vec<CertificateDer<'static>>,
) -> Result<Arc<ClientConfig>, OAuthError> {
    let mut roots = RootCertStore::empty();
    for certificate in certificates {
        roots.add(certificate).map_err(tls_setup_error)?;
    }
    config_from_roots(roots)
}

pub(super) async fn post_form(
    tls: &Arc<ClientConfig>,
    token_url: &str,
    form: String,
    timeout: Duration,
) -> Result<Reply, OAuthError> {
    let target = Target::parse(token_url)?;
    tokio::time::timeout(timeout, exchange(tls, &target, form))
        .await
        .map_err(|_| OAuthError::TokenEndpointTimeout)?
}

fn config_from_roots(roots: RootCertStore) -> Result<Arc<ClientConfig>, OAuthError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(tls_setup_error)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

fn tls_setup_error(error: rustls::Error) -> OAuthError {
    OAuthError::TokenEndpointTls(io::Error::other(error))
}

async fn exchange(
    tls: &Arc<ClientConfig>,
    target: &Target,
    form: String,
) -> Result<Reply, OAuthError> {
    let tcp = TcpStream::connect((target.host.as_str(), target.port))
        .await
        .map_err(OAuthError::TokenEndpointUnreachable)?;
    let stream = TlsConnector::from(Arc::clone(tls))
        .connect(target.server_name.clone(), tcp)
        .await
        .map_err(OAuthError::TokenEndpointTls)?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(OAuthError::TokenEndpointProtocol)?;
    let _driver = DriverGuard(tokio::spawn(async move {
        connection.await.ok();
    }));
    let response = sender
        .send_request(target.request(form)?)
        .await
        .map_err(OAuthError::TokenEndpointProtocol)?;
    let status = response.status().as_u16();
    let body = Limited::new(response.into_body(), MAX_RESPONSE_BYTES)
        .collect()
        .await
        .map_err(body_error)?
        .to_bytes();
    Ok(Reply { status, body })
}

fn body_error(error: Box<dyn Error + Send + Sync>) -> OAuthError {
    match error.downcast::<hyper::Error>() {
        Ok(protocol) => OAuthError::TokenEndpointProtocol(*protocol),
        Err(_) => OAuthError::TokenResponseTooLarge,
    }
}

impl Target {
    fn parse(text: &str) -> Result<Self, OAuthError> {
        let url = Url::parse(text).map_err(|_| OAuthError::InvalidEndpoint)?;
        if url.scheme() != "https" {
            return Err(OAuthError::InvalidEndpoint);
        }
        let host = url
            .host_str()
            .filter(|host| !host.is_empty())
            .ok_or(OAuthError::InvalidEndpoint)?;
        let server_name =
            ServerName::try_from(host.to_owned()).map_err(|_| OAuthError::InvalidEndpoint)?;
        let port = url
            .port_or_known_default()
            .ok_or(OAuthError::InvalidEndpoint)?;
        let host_header = match url.port() {
            Some(explicit) => format!("{host}:{explicit}"),
            None => host.to_owned(),
        };
        Ok(Self {
            server_name,
            host: host.to_owned(),
            port,
            host_header,
            path: url.path().to_owned(),
        })
    }

    fn request(&self, form: String) -> Result<Request<Full<Bytes>>, OAuthError> {
        Request::builder()
            .method(Method::POST)
            .uri(&self.path)
            .header(HOST, &self.host_header)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ACCEPT, "application/json")
            .header(CONNECTION, "close")
            .body(Full::new(Bytes::from(form)))
            .map_err(|_| OAuthError::InvalidEndpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_url_is_an_invalid_endpoint() {
        let result = Target::parse("http://127.0.0.1:4000/token");

        assert!(matches!(result, Err(OAuthError::InvalidEndpoint)));
    }

    #[test]
    fn url_without_host_is_an_invalid_endpoint() {
        let result = Target::parse("https://");

        assert!(matches!(result, Err(OAuthError::InvalidEndpoint)));
    }

    #[test]
    fn https_url_keeps_explicit_port_in_host_header() {
        let target = Target::parse("https://127.0.0.1:4000/token").unwrap();

        assert_eq!(target.host_header, "127.0.0.1:4000");
        assert_eq!(target.path, "/token");
    }
}
