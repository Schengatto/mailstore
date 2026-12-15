mod request;

use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use secrecy::ExposeSecret;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use super::callback::CallbackParameters;
use super::error::OAuthError;
use super::pkce::AuthorizationState;
use super::redirect::AuthorizationRedirect;
use request::Reply;

pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);

const CALLBACK_PATH: &str = "/callback";
const MAX_CONNECTIONS: usize = 8;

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

    async fn serve(
        &self,
        expected_state: Arc<AuthorizationState>,
    ) -> Result<CallbackParameters, OAuthError> {
        let mut connections = JoinSet::new();
        loop {
            let accepting = connections.len() < MAX_CONNECTIONS;
            tokio::select! {
                accepted = self.listener.accept(), if accepting => match accepted {
                    Ok((stream, _)) => {
                        connections.spawn(answer(stream, Arc::clone(&expected_state)));
                    }
                    Err(error) if is_transient(&error) => {}
                    Err(error) => return Err(OAuthError::RedirectUnavailable(error)),
                },
                Some(finished) = connections.join_next() => {
                    if let Ok(Some(parameters)) = finished {
                        return Ok(parameters);
                    }
                }
            }
        }
    }
}

impl AuthorizationRedirect for LoopbackRedirect {
    fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    async fn wait_for_callback(
        self,
        expected_state: Arc<AuthorizationState>,
    ) -> Result<CallbackParameters, OAuthError> {
        tokio::time::timeout(self.callback_timeout, self.serve(expected_state))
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

async fn answer(
    mut stream: TcpStream,
    expected_state: Arc<AuthorizationState>,
) -> Option<CallbackParameters> {
    match request::read_callback_target(&mut stream).await {
        Ok(target) => {
            let accepted = request::callback_parameters(&target)
                .filter(|parameters| carries_state(parameters, &expected_state));
            let reply = if accepted.is_some() {
                Reply::Page
            } else {
                Reply::BadRequest
            };
            request::respond(&mut stream, reply).await;
            accepted
        }
        Err(reply) => {
            request::respond(&mut stream, reply).await;
            None
        }
    }
}

fn carries_state(parameters: &CallbackParameters, expected_state: &AuthorizationState) -> bool {
    parameters
        .state
        .as_ref()
        .is_some_and(|received| expected_state.matches(received.expose_secret()))
}
