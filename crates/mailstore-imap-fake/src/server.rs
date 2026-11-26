use std::net::SocketAddr;
use std::sync::Arc;

use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use crate::certificates::TestCertificates;
use crate::connection::{Connection, ConnectionContext, SessionEnd};
use crate::error::FakeServerError;
use crate::recorder::{CommandLog, RecordedCommand};
use crate::script::{FakeScript, ListenMode};

pub struct FakeImapServer {
    address: SocketAddr,
    ca_certificate: CertificateDer<'static>,
    log: CommandLog,
    accept_task: JoinHandle<()>,
}

impl FakeImapServer {
    pub async fn start(script: FakeScript) -> Result<Self, FakeServerError> {
        let certificates = TestCertificates::generate()?;
        let ca_certificate = certificates.ca_certificate.clone();
        let acceptor = acceptor(certificates)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let log = CommandLog::default();
        let context = Arc::new(ConnectionContext {
            script,
            log: log.clone(),
        });
        let accept_task = tokio::spawn(accept_loop(listener, acceptor, context));
        Ok(Self {
            address,
            ca_certificate,
            log,
            accept_task,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn ca_certificate(&self) -> CertificateDer<'static> {
        self.ca_certificate.clone()
    }

    pub fn commands(&self) -> Vec<RecordedCommand> {
        self.log.snapshot()
    }
}

impl Drop for FakeImapServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

fn acceptor(certificates: TestCertificates) -> Result<TlsAcceptor, FakeServerError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certificates.server_chain, certificates.server_key)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

async fn accept_loop(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    context: Arc<ConnectionContext>,
) {
    while let Ok((tcp, _)) = listener.accept().await {
        let session = handle_connection(tcp, acceptor.clone(), Arc::clone(&context));
        tokio::spawn(async move {
            session.await.ok();
        });
    }
}

async fn handle_connection(
    tcp: TcpStream,
    acceptor: TlsAcceptor,
    context: Arc<ConnectionContext>,
) -> Result<(), FakeServerError> {
    let mode = context.script.mode;
    let mut connection = Connection::new(context);
    match mode {
        ListenMode::ImplicitTls => {
            let tls = acceptor.accept(tcp).await?;
            connection.state.encrypted = true;
            connection.greet_and_serve(tls).await?;
        }
        ListenMode::StartTls => {
            let (tcp, end) = connection.greet_and_serve(tcp).await?;
            if end == SessionEnd::UpgradeToTls {
                let tls = acceptor.accept(tcp).await?;
                connection.state.encrypted = true;
                connection.serve(tls).await?;
            }
        }
    }
    Ok(())
}
