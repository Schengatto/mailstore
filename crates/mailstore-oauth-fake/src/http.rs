use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const HEAD_LIMIT: usize = 8 * 1024;
const BODY_LIMIT: usize = 16 * 1024;
const HEAD_END: &[u8] = b"\r\n\r\n";

pub(crate) struct HttpRequest {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

pub(crate) struct HttpReply {
    pub status: u16,
    pub body: String,
}

pub(crate) struct Rejected(pub u16);

impl From<std::io::Error> for Rejected {
    fn from(_: std::io::Error) -> Self {
        Self(400)
    }
}

struct RequestHead {
    method: String,
    path: String,
    content_length: usize,
}

pub(crate) async fn read_request<S: AsyncRead + Unpin>(
    stream: &mut S,
) -> Result<HttpRequest, Rejected> {
    let (head_text, mut body) = read_head(stream).await?;
    let head = parse_head(&head_text)?;
    if head.content_length > BODY_LIMIT {
        return Err(Rejected(413));
    }
    fill_body(stream, &mut body, head.content_length).await?;
    Ok(HttpRequest {
        method: head.method,
        path: head.path,
        body,
    })
}

pub(crate) async fn write_reply<S: AsyncWrite + Unpin>(
    stream: &mut S,
    reply: &HttpReply,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reason(reply.status),
        reply.body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(reply.body.as_bytes()).await?;
    stream.flush().await?;
    stream.shutdown().await
}

async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> Result<(String, Vec<u8>), Rejected> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match find_head_end(&buffer) {
            Some(end) if end > HEAD_LIMIT => return Err(Rejected(431)),
            Some(end) => {
                let rest = buffer.split_off(end + HEAD_END.len());
                let text = String::from_utf8(buffer).map_err(|_| Rejected(400))?;
                return Ok((text, rest));
            }
            None if buffer.len() > HEAD_LIMIT => return Err(Rejected(431)),
            None => {}
        }
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err(Rejected(400));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

async fn fill_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    body: &mut Vec<u8>,
    length: usize,
) -> Result<(), Rejected> {
    let mut chunk = [0u8; 1024];
    while body.len() < length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err(Rejected(400));
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Ok(())
}

fn find_head_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(HEAD_END.len())
        .position(|window| window == HEAD_END)
}

fn parse_head(text: &str) -> Result<RequestHead, Rejected> {
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next().unwrap_or_default().split_whitespace();
    let (Some(method), Some(path)) = (request_line.next(), request_line.next()) else {
        return Err(Rejected(400));
    };
    let content_length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .map_or(Ok(0), |(_, value)| value.trim().parse::<usize>())
        .map_err(|_| Rejected(400))?;
    Ok(RequestHead {
        method: method.to_owned(),
        path: path.to_owned(),
        content_length,
    })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Status",
    }
}
