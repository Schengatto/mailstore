use std::io::{Error, ErrorKind, Result};
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use url::Url;
use url::form_urlencoded::Serializer;

use crate::server::FakeAuthorizationServer;
use crate::state::ServerState;

const UNRELATED_CHALLENGE: &str = "unrelated-challenge";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserBehaviour {
    Consent,
    Deny,
    AuthorizationError(&'static str),
    WrongState,
    OmitState,
    WrongChallenge,
    Ignore,
}

pub struct FakeBrowser {
    pub behaviour: BrowserBehaviour,
    state: Arc<ServerState>,
}

struct RedirectTarget {
    host: String,
    port: u16,
    path: String,
}

impl FakeBrowser {
    pub fn new(server: &FakeAuthorizationServer, behaviour: BrowserBehaviour) -> Self {
        Self {
            behaviour,
            state: server.shared_state(),
        }
    }

    pub fn open(&self, authorization_url: &str) -> Result<()> {
        if self.behaviour == BrowserBehaviour::Ignore {
            return Ok(());
        }
        let url = Url::parse(authorization_url).map_err(invalid_input)?;
        let redirect = redirect_target(&required_parameter(&url, "redirect_uri")?)?;
        let state = required_parameter(&url, "state")?;
        let challenge = required_parameter(&url, "code_challenge")?;
        let query = self.callback_query(&state, &challenge);
        let handle = tokio::runtime::Handle::try_current().map_err(Error::other)?;
        handle.spawn(async move {
            deliver(&redirect, &query).await.ok();
        });
        Ok(())
    }

    fn callback_query(&self, state: &str, challenge: &str) -> String {
        let mut query = Serializer::new(String::new());
        match self.behaviour {
            BrowserBehaviour::Consent => {
                query.append_pair("code", &self.state.issue_code(challenge));
                query.append_pair("state", state);
            }
            BrowserBehaviour::Deny => {
                query.append_pair("error", "access_denied");
                query.append_pair("state", state);
            }
            BrowserBehaviour::AuthorizationError(error) => {
                query.append_pair("error", error);
                query.append_pair("state", state);
            }
            BrowserBehaviour::WrongState => {
                query.append_pair("code", &self.state.issue_code(challenge));
                query.append_pair("state", &alter_one_character(state));
            }
            BrowserBehaviour::OmitState => {
                query.append_pair("code", &self.state.issue_code(challenge));
            }
            BrowserBehaviour::WrongChallenge => {
                query.append_pair("code", &self.state.issue_code(UNRELATED_CHALLENGE));
                query.append_pair("state", state);
            }
            BrowserBehaviour::Ignore => {}
        }
        query.finish()
    }
}

fn invalid_input(error: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::new(ErrorKind::InvalidInput, error)
}

fn required_parameter(url: &Url, name: &str) -> Result<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, format!("missing {name}")))
}

fn redirect_target(redirect_uri: &str) -> Result<RedirectTarget> {
    let url = Url::parse(redirect_uri).map_err(invalid_input)?;
    let host = url
        .host_str()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "redirect host missing"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "redirect port missing"))?;
    Ok(RedirectTarget {
        host: host.to_owned(),
        port,
        path: url.path().to_owned(),
    })
}

fn alter_one_character(state: &str) -> String {
    let mut characters: Vec<char> = state.chars().collect();
    let replacement = |last: char| if last == 'A' { 'B' } else { 'A' };
    match characters.last_mut() {
        Some(last) => *last = replacement(*last),
        None => characters.push('A'),
    }
    characters.into_iter().collect()
}

async fn deliver(redirect: &RedirectTarget, query: &str) -> Result<()> {
    let mut stream = TcpStream::connect((redirect.host.as_str(), redirect.port)).await?;
    let request = format!(
        "GET {}?{query} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n\r\n",
        redirect.path, redirect.host, redirect.port
    );
    stream.write_all(request.as_bytes()).await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    Ok(())
}
