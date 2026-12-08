use std::net::SocketAddr;
use std::sync::Arc;

use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use crate::certificates::TestCertificates;
use crate::error::FakeError;
use crate::http::{HttpReply, Rejected, read_request, write_reply};
use crate::script::TokenScript;
use crate::state::{ServerState, TokenRequest};
use crate::token_endpoint::{Outcome, error_reply, respond};

pub struct FakeAuthorizationServer {
    address: SocketAddr,
    ca_certificate: CertificateDer<'static>,
    state: Arc<ServerState>,
    accept_task: JoinHandle<()>,
}

impl FakeAuthorizationServer {
    pub async fn start(script: TokenScript) -> Result<Self, FakeError> {
        let certificates = TestCertificates::generate()?;
        let ca_certificate = certificates.ca_certificate.clone();
        let acceptor = acceptor(certificates)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let state = Arc::new(ServerState::new(script));
        let accept_task = tokio::spawn(accept_loop(listener, acceptor, Arc::clone(&state)));
        Ok(Self {
            address,
            ca_certificate,
            state,
            accept_task,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn ca_certificate(&self) -> CertificateDer<'static> {
        self.ca_certificate.clone()
    }

    pub fn authorization_url(&self) -> String {
        format!("https://127.0.0.1:{}/authorize", self.address.port())
    }

    pub fn token_url(&self) -> String {
        format!("https://127.0.0.1:{}/token", self.address.port())
    }

    pub fn issue_code(&self, challenge: &str) -> String {
        self.state.issue_code(challenge)
    }

    pub fn issue_refresh_token(&self) -> String {
        self.state.issue_refresh_token()
    }

    pub fn requests(&self) -> Vec<TokenRequest> {
        self.state.requests()
    }

    pub(crate) fn shared_state(&self) -> Arc<ServerState> {
        Arc::clone(&self.state)
    }
}

impl Drop for FakeAuthorizationServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

fn acceptor(certificates: TestCertificates) -> Result<TlsAcceptor, FakeError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certificates.server_chain, certificates.server_key)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

async fn accept_loop(listener: TcpListener, acceptor: TlsAcceptor, state: Arc<ServerState>) {
    while let Ok((tcp, _)) = listener.accept().await {
        let session = serve_connection(tcp, acceptor.clone(), Arc::clone(&state));
        tokio::spawn(async move {
            session.await.ok();
        });
    }
}

async fn serve_connection(
    tcp: TcpStream,
    acceptor: TlsAcceptor,
    state: Arc<ServerState>,
) -> std::io::Result<()> {
    let mut tls = acceptor.accept(tcp).await?;
    let reply: HttpReply = match read_request(&mut tls).await {
        Err(Rejected(status)) => error_reply(status, "invalid_request"),
        Ok(request) => match respond(&state, &request) {
            Outcome::Reply(reply) => reply,
            Outcome::Stall => std::future::pending().await,
        },
    };
    write_reply(&mut tls, &reply).await
}
