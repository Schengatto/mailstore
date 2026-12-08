mod request;

use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};

use super::authorization::CallbackParameters;
use super::error::OAuthError;
use super::redirect::AuthorizationRedirect;
use request::Reply;

pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);

const CALLBACK_PATH: &str = "/callback";

#[derive(Debug)]
pub struct LoopbackRedirect {
    listener: TcpListener,
    address: SocketAddr,
    redirect_uri: String,
    callback_timeout: Duration,
}

impl LoopbackRedirect {
    pub async fn bind() -> Result<Self, OAuthError> {
        Self::bind_with_timeout(CALLBACK_TIMEOUT).await
    }

    pub async fn bind_with_timeout(timeout: Duration) -> Result<Self, OAuthError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(OAuthError::RedirectUnavailable)?;
        let address = listener
            .local_addr()
            .map_err(OAuthError::RedirectUnavailable)?;
        Ok(Self {
            listener,
            address,
            redirect_uri: format!("http://{address}{CALLBACK_PATH}"),
            callback_timeout: timeout,
        })
    }

    pub fn local_address(&self) -> SocketAddr {
        self.address
    }

    async fn serve(&self) -> Result<CallbackParameters, OAuthError> {
        loop {
            let stream = match self.listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) if is_transient(&error) => continue,
                Err(error) => return Err(OAuthError::RedirectUnavailable(error)),
            };
            if let Some(outcome) = answer(stream).await {
                return outcome;
            }
        }
    }
}

impl AuthorizationRedirect for LoopbackRedirect {
    fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    async fn wait_for_callback(self) -> Result<CallbackParameters, OAuthError> {
        tokio::time::timeout(self.callback_timeout, self.serve())
            .await
            .map_err(|_| OAuthError::CallbackTimeout)?
    }
}

fn is_transient(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset
    )
}

async fn answer(mut stream: TcpStream) -> Option<Result<CallbackParameters, OAuthError>> {
    match request::read_callback_target(&mut stream).await {
        Ok(target) => {
            request::respond(&mut stream, Reply::Page).await;
            Some(request::callback_parameters(&target))
        }
        Err(reply) => {
            request::respond(&mut stream, reply).await;
            None
        }
    }
}
