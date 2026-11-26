use std::fmt::Debug;
use std::io;
use std::pin::Pin;
use std::time::Duration;

use async_imap::Client;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_io_timeout::TimeoutStream;

use crate::error::ImapError;
use crate::settings::{ConnectionSettings, ServerEndpoint, TlsMode};

type Transport = Pin<Box<TimeoutStream<TcpStream>>>;

pub(crate) type ImapStream = tokio_rustls::client::TlsStream<Transport>;

pub(crate) async fn establish(
    settings: &ConnectionSettings,
) -> Result<Client<ImapStream>, ImapError> {
    tokio::time::timeout(
        settings.timeouts.handshake,
        establish_within_deadline(settings),
    )
    .await
    .map_err(|_| ImapError::Timeout)?
}

async fn establish_within_deadline(
    settings: &ConnectionSettings,
) -> Result<Client<ImapStream>, ImapError> {
    let transport = open_transport(&settings.endpoint, settings.timeouts.inactivity).await?;
    match settings.endpoint.tls_mode {
        TlsMode::Tls => implicit_tls(transport, settings).await,
        TlsMode::StartTls => start_tls(transport, settings).await,
    }
}

async fn open_transport(
    endpoint: &ServerEndpoint,
    inactivity: Duration,
) -> Result<Transport, ImapError> {
    let tcp = TcpStream::connect((endpoint.host.as_str(), endpoint.port.get()))
        .await
        .map_err(ImapError::Connect)?;
    let mut transport = Box::pin(TimeoutStream::new(tcp));
    transport.as_mut().set_read_timeout_pinned(Some(inactivity));
    transport
        .as_mut()
        .set_write_timeout_pinned(Some(inactivity));
    Ok(transport)
}

async fn implicit_tls(
    transport: Transport,
    settings: &ConnectionSettings,
) -> Result<Client<ImapStream>, ImapError> {
    let tls = encrypt(transport, settings).await?;
    let mut client = Client::new(tls);
    read_greeting(&mut client).await?;
    Ok(client)
}

async fn start_tls(
    transport: Transport,
    settings: &ConnectionSettings,
) -> Result<Client<ImapStream>, ImapError> {
    let mut plain_client = Client::new(transport);
    read_greeting(&mut plain_client).await?;
    plain_client
        .run_command_and_check_ok("STARTTLS", None)
        .await
        .map_err(start_tls_error)?;
    let tls = encrypt(plain_client.into_inner(), settings).await?;
    Ok(Client::new(tls))
}

async fn encrypt(
    transport: Transport,
    settings: &ConnectionSettings,
) -> Result<ImapStream, ImapError> {
    let name = server_name(&settings.endpoint.host)?;
    settings
        .trust
        .connector()
        .connect(name, transport)
        .await
        .map_err(tls_failure)
}

fn tls_failure(error: io::Error) -> ImapError {
    match error.kind() {
        io::ErrorKind::TimedOut => ImapError::Timeout,
        _ => ImapError::Tls(error),
    }
}

async fn read_greeting<T>(client: &mut Client<T>) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    match client.read_response().await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(ImapError::ConnectionClosed),
        Err(error) => Err(async_imap::error::Error::Io(error).into()),
    }
}

fn server_name(host: &str) -> Result<ServerName<'static>, ImapError> {
    ServerName::try_from(host.to_owned()).map_err(|_| ImapError::InvalidServerName(host.to_owned()))
}

fn start_tls_error(error: async_imap::error::Error) -> ImapError {
    match error {
        async_imap::error::Error::No(_) | async_imap::error::Error::Bad(_) => {
            ImapError::StartTlsRejected
        }
        other => ImapError::from(other),
    }
}
