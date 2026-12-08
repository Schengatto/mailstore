use std::time::Duration;

use secrecy::SecretString;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use url::Url;

use super::CALLBACK_PATH;
use crate::oauth::authorization::CallbackParameters;
use crate::oauth::error::OAuthError;

const HEAD_DEADLINE: Duration = Duration::from_secs(10);
const DRAIN_DEADLINE: Duration = Duration::from_millis(200);
const HEAD_LIMIT: usize = 8 * 1024;
const READ_CHUNK: usize = 1024;
const HEAD_END: &[u8] = b"\r\n\r\n";
const PAGE_BODY: &str =
    "MailStore sign-in finished. You can close this tab and return to MailStore.";

#[derive(Clone, Copy)]
pub(super) enum Reply {
    Page,
    BadRequest,
    NotFound,
    MethodNotAllowed,
    HeadTooLarge,
}

impl Reply {
    fn status(self) -> &'static str {
        match self {
            Self::Page => "200 OK",
            Self::BadRequest => "400 Bad Request",
            Self::NotFound => "404 Not Found",
            Self::MethodNotAllowed => "405 Method Not Allowed",
            Self::HeadTooLarge => "431 Request Header Fields Too Large",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Self::Page => PAGE_BODY,
            other => other.status(),
        }
    }

    fn render(self) -> String {
        let body = self.body();
        format!(
            "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n\
             Content-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\n\
             Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
            self.status(),
            body.len()
        )
    }
}

pub(super) async fn read_callback_target(stream: &mut TcpStream) -> Result<Url, Reply> {
    let head = timeout(HEAD_DEADLINE, read_head(stream))
        .await
        .map_err(|_| Reply::BadRequest)??;
    let request_line = head.split(|byte| *byte == b'\n').next().unwrap_or_default();
    let request_line = std::str::from_utf8(request_line).map_err(|_| Reply::BadRequest)?;
    parse_request_line(request_line.trim_end_matches('\r'))
}

pub(super) fn callback_parameters(target: &Url) -> Result<CallbackParameters, OAuthError> {
    let mut parameters = CallbackParameters::default();
    for (key, value) in target.query_pairs() {
        match key.as_ref() {
            "code" => store(&mut parameters.code, SecretString::from(value.into_owned()))?,
            "state" => store(&mut parameters.state, SecretString::from(value.into_owned()))?,
            "error" => store(&mut parameters.error, value.into_owned())?,
            _ => {}
        }
    }
    Ok(parameters)
}

pub(super) async fn respond(stream: &mut TcpStream, reply: Reply) {
    let _ = stream.write_all(reply.render().as_bytes()).await;
    let _ = stream.shutdown().await;
    let _ = timeout(DRAIN_DEADLINE, drain(stream)).await;
}

fn store<T>(slot: &mut Option<T>, value: T) -> Result<(), OAuthError> {
    if slot.is_some() {
        return Err(OAuthError::MalformedCallback);
    }
    *slot = Some(value);
    Ok(())
}

async fn read_head(stream: &mut TcpStream) -> Result<Vec<u8>, Reply> {
    let mut head = Vec::with_capacity(HEAD_LIMIT + READ_CHUNK);
    let mut chunk = [0_u8; READ_CHUNK];
    loop {
        let count = stream
            .read(&mut chunk)
            .await
            .map_err(|_| Reply::BadRequest)?;
        if count == 0 {
            return Err(Reply::BadRequest);
        }
        head.extend_from_slice(&chunk[..count]);
        match head.windows(HEAD_END.len()).position(|window| window == HEAD_END) {
            Some(end) if end <= HEAD_LIMIT => {
                head.truncate(end);
                return Ok(head);
            }
            Some(_) => return Err(Reply::HeadTooLarge),
            None if head.len() > HEAD_LIMIT => return Err(Reply::HeadTooLarge),
            None => {}
        }
    }
}

fn parse_request_line(line: &str) -> Result<Url, Reply> {
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Reply::BadRequest);
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(Reply::BadRequest);
    }
    if method != "GET" {
        return Err(Reply::MethodNotAllowed);
    }
    let url = Url::parse(&format!("http://127.0.0.1{target}")).map_err(|_| Reply::BadRequest)?;
    if url.path() != CALLBACK_PATH {
        return Err(Reply::NotFound);
    }
    Ok(url)
}

async fn drain(stream: &mut TcpStream) {
    let mut chunk = [0_u8; READ_CHUNK];
    while matches!(stream.read(&mut chunk).await, Ok(count) if count > 0) {}
}
