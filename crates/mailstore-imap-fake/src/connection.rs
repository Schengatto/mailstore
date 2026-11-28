use std::future::pending;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use crate::error::FakeServerError;
use crate::recorder::{CommandLog, RecordedCommand};
use crate::request::{Request, parse_request};
use crate::responder::{
    ConnectionState, Reply, authenticate_outcome, bearer_matches, greeting, respond,
};
use crate::script::{FakeScript, Fault};

pub(crate) struct ConnectionContext {
    pub script: FakeScript,
    pub log: CommandLog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionEnd {
    Closed,
    UpgradeToTls,
}

enum Flow {
    Continue,
    End(SessionEnd),
}

pub(crate) struct Connection {
    pub context: Arc<ConnectionContext>,
    pub state: ConnectionState,
}

async fn write_reply<S>(reader: &mut BufReader<S>, bytes: &[u8]) -> Result<(), FakeServerError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let stream = reader.get_mut();
    stream.write_all(bytes).await?;
    stream.flush().await?;
    Ok(())
}

impl Connection {
    pub(crate) fn new(context: Arc<ConnectionContext>) -> Self {
        Self {
            context,
            state: ConnectionState::default(),
        }
    }

    pub(crate) async fn greet_and_serve<S>(
        &mut self,
        mut stream: S,
    ) -> Result<(S, SessionEnd), FakeServerError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        if self.context.script.has_fault(Fault::SilentGreeting) {
            pending::<()>().await;
        }
        stream.write_all(&greeting(&self.state)).await?;
        stream.flush().await?;
        self.serve(stream).await
    }

    pub(crate) async fn serve<S>(&mut self, stream: S) -> Result<(S, SessionEnd), FakeServerError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).await? == 0 {
                return Ok((reader.into_inner(), SessionEnd::Closed));
            }
            if let Flow::End(end) = self.handle_line(&mut reader, &line).await? {
                return Ok((reader.into_inner(), end));
            }
        }
    }

    async fn handle_line<S>(
        &mut self,
        reader: &mut BufReader<S>,
        line: &str,
    ) -> Result<Flow, FakeServerError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let Some(request) = parse_request(line) else {
            write_reply(reader, b"* BAD unparsable command\r\n").await?;
            return Ok(Flow::Continue);
        };
        self.record(&request);
        if self.context.script.stalls(&request) {
            pending::<()>().await;
        }
        let reply = respond(&request, &mut self.state, &self.context.script);
        self.deliver(reader, reply, &request.tag).await
    }

    fn record(&self, request: &Request) {
        self.context.log.record(RecordedCommand {
            verb: request.verb.clone(),
            arguments: request.raw_arguments.clone(),
            encrypted: self.state.encrypted,
        });
    }

    async fn deliver<S>(
        &mut self,
        reader: &mut BufReader<S>,
        reply: Reply,
        tag: &str,
    ) -> Result<Flow, FakeServerError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        match reply {
            Reply::Send(bytes) => write_reply(reader, &bytes).await.map(|()| Flow::Continue),
            Reply::UpgradeToTls(bytes) => {
                write_reply(reader, &bytes).await?;
                Ok(Flow::End(SessionEnd::UpgradeToTls))
            }
            Reply::Challenge => {
                self.answer_challenge(reader, tag).await?;
                Ok(Flow::Continue)
            }
            Reply::Close(bytes) => {
                write_reply(reader, &bytes).await?;
                reader.get_mut().shutdown().await?;
                Ok(Flow::End(SessionEnd::Closed))
            }
            Reply::Repeat(bytes) => loop {
                write_reply(reader, &bytes).await?;
            },
        }
    }

    async fn answer_challenge<S>(
        &mut self,
        reader: &mut BufReader<S>,
        tag: &str,
    ) -> Result<(), FakeServerError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        write_reply(reader, b"+ \r\n").await?;
        let mut continuation = String::new();
        reader.read_line(&mut continuation).await?;
        let account = &self.context.script.account;
        let accepted = STANDARD
            .decode(continuation.trim())
            .is_ok_and(|decoded| bearer_matches(&decoded, account));
        let outcome = authenticate_outcome(tag, accepted, &mut self.state);
        write_reply(reader, &outcome).await
    }
}
