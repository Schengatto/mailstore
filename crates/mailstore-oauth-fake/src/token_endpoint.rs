use serde_json::{Value, json};

use crate::http::{HttpReply, HttpRequest};
use crate::script::TokenFault;
use crate::state::{IssuedTokens, ServerState, TokenRequest};

const OVERSIZED_PADDING_BYTES: usize = 1024 * 1024;
const SCOPE: &str = "mail";

pub(crate) enum Outcome {
    Reply(HttpReply),
    Stall,
}

pub(crate) fn respond(state: &ServerState, request: &HttpRequest) -> Outcome {
    if request.method != "POST" || request.path != "/token" {
        return Outcome::Reply(error_reply(404, "not_found"));
    }
    let token_request = TokenRequest {
        fields: url::form_urlencoded::parse(&request.body)
            .into_owned()
            .collect(),
    };
    state.record(token_request.clone());
    let fault = state.script().fault;
    if fault == Some(TokenFault::Stall) {
        return Outcome::Stall;
    }
    let grant_type = token_request.field("grant_type").unwrap_or_default();
    match faulted_reply(fault, grant_type) {
        Some(reply) => Outcome::Reply(reply),
        None => Outcome::Reply(grant_reply(state, &token_request, grant_type)),
    }
}

fn faulted_reply(fault: Option<TokenFault>, grant_type: &str) -> Option<HttpReply> {
    match fault? {
        TokenFault::InvalidGrant => Some(error_reply(400, "invalid_grant")),
        TokenFault::InvalidGrantOnRefresh if grant_type == "refresh_token" => {
            Some(error_reply(400, "invalid_grant"))
        }
        TokenFault::ErrorCode(code) => Some(error_reply(400, code)),
        TokenFault::Status(status) => Some(HttpReply {
            status,
            body: "{}".to_owned(),
        }),
        TokenFault::OversizedBody => Some(HttpReply {
            status: 200,
            body: format!(
                "{{\"access_token\":\"{}\"}}",
                "a".repeat(OVERSIZED_PADDING_BYTES)
            ),
        }),
        TokenFault::MalformedJson => Some(HttpReply {
            status: 200,
            body: "{\"access_token\":".to_owned(),
        }),
        TokenFault::InvalidGrantOnRefresh | TokenFault::TokenType(_) | TokenFault::Stall => None,
    }
}

fn grant_reply(state: &ServerState, request: &TokenRequest, grant_type: &str) -> HttpReply {
    let field = |name: &str| request.field(name).unwrap_or_default();
    let issued = match grant_type {
        "authorization_code" => state.exchange_code(field("code"), field("code_verifier")),
        "refresh_token" => state.refresh(field("refresh_token")),
        _ => return error_reply(400, "unsupported_grant_type"),
    };
    match issued {
        Some(tokens) => success_reply(state, &tokens),
        None => error_reply(400, "invalid_grant"),
    }
}

fn success_reply(state: &ServerState, tokens: &IssuedTokens) -> HttpReply {
    let script = state.script();
    let token_type = match script.fault {
        Some(TokenFault::TokenType(token_type)) => token_type,
        _ => "Bearer",
    };
    let mut body = json!({
        "access_token": tokens.access_token,
        "token_type": token_type,
        "expires_in": script.expires_in,
        "scope": SCOPE,
    });
    if let (Some(refresh_token), Some(object)) = (&tokens.refresh_token, body.as_object_mut()) {
        object.insert(
            "refresh_token".to_owned(),
            Value::from(refresh_token.as_str()),
        );
    }
    HttpReply {
        status: 200,
        body: body.to_string(),
    }
}

pub(crate) fn error_reply(status: u16, error: &str) -> HttpReply {
    HttpReply {
        status,
        body: json!({ "error": error }).to_string(),
    }
}
