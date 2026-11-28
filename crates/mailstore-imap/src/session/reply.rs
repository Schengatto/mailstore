use async_imap::error::{Error as ClientError, ParseError, ValidateError};
use async_imap::imap_proto::{Outcome, RequestId, Response, Status};

use super::ReadOnlySession;
use crate::error::ImapError;

pub const MAX_REPLY_BYTES: usize = 16 * 1024 * 1024;

struct ReplyBudget {
    remaining: usize,
}

impl ReplyBudget {
    fn spend(&mut self, bytes: usize) -> Result<(), ImapError> {
        self.remaining = self.remaining.checked_sub(bytes).ok_or_else(|| {
            ClientError::Parse(ParseError::Unexpected(format!(
                "untagged reply exceeds {MAX_REPLY_BYTES} bytes"
            )))
        })?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReplyLine {
    Charged,
    Payload,
}

impl ReadOnlySession {
    pub(super) async fn read_tagged_reply<F>(
        &mut self,
        tag: &RequestId,
        mut on_untagged: F,
    ) -> Result<(), ImapError>
    where
        F: FnMut(&Response<'_>),
    {
        self.read_reply_with_payload(tag, |response| {
            on_untagged(response);
            ReplyLine::Charged
        })
        .await
    }

    pub(super) async fn read_reply_with_payload<F>(
        &mut self,
        tag: &RequestId,
        mut on_untagged: F,
    ) -> Result<(), ImapError>
    where
        F: FnMut(&Response<'_>) -> ReplyLine,
    {
        let mut budget = ReplyBudget {
            remaining: MAX_REPLY_BYTES,
        };
        loop {
            let response = self
                .inner
                .read_response()
                .await
                .map_err(ClientError::Io)?
                .ok_or(ImapError::ConnectionClosed)?;
            match response.parsed() {
                Response::Done {
                    tag: done,
                    status,
                    outcome,
                } if done == tag => return completion(status, outcome),
                untagged => {
                    if on_untagged(untagged) == ReplyLine::Charged {
                        budget.spend(line_length(response.borrow_owner()))?;
                    }
                }
            }
        }
    }
}

fn line_length(read_buffer: &[u8]) -> usize {
    Response::parse(read_buffer).map_or(read_buffer.len(), |(rest, _)| {
        read_buffer.len() - rest.len()
    })
}

fn completion(status: &Status, outcome: &Outcome<'_>) -> Result<(), ImapError> {
    let text = outcome
        .information
        .as_deref()
        .unwrap_or_default()
        .to_owned();
    match status {
        Status::Ok => Ok(()),
        Status::No => Err(ClientError::No(text).into()),
        _ => Err(ClientError::Bad(text).into()),
    }
}

pub(super) fn quoted(name: &str) -> Result<String, ImapError> {
    if let Some(invalid) = name
        .chars()
        .find(|character| matches!(character, '\r' | '\n'))
    {
        return Err(ClientError::Validate(ValidateError(invalid)).into());
    }
    Ok(format!(
        "\"{}\"",
        name.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(information: &str) -> Outcome<'_> {
        Outcome {
            code: None,
            information: Some(information.into()),
        }
    }

    #[test]
    fn reply_budget_fails_with_a_protocol_error_once_spent() {
        let mut budget = ReplyBudget { remaining: 10 };

        assert!(budget.spend(6).is_ok());
        assert!(budget.spend(4).is_ok());
        assert!(matches!(budget.spend(1), Err(ImapError::Protocol(_))));
    }

    #[test]
    fn line_length_counts_only_the_parsed_line() {
        let line = b"* LIST () \"/\" INBOX\r\n";
        let mut read_buffer = line.to_vec();
        read_buffer.extend_from_slice(b"* LIST () \"/\" Se");
        read_buffer.resize(4096, 0);

        assert_eq!(line_length(&read_buffer), line.len());
    }

    #[test]
    fn tagged_ok_completes_the_command() {
        assert!(completion(&Status::Ok, &outcome("done")).is_ok());
    }

    #[test]
    fn tagged_no_is_rejected_with_the_server_text() {
        let result = completion(&Status::No, &outcome("Server Unavailable"));

        assert!(matches!(result, Err(ImapError::Rejected(text)) if text == "Server Unavailable"));
    }

    #[test]
    fn tagged_bad_and_unexpected_statuses_are_protocol_errors() {
        for status in [Status::Bad, Status::Bye, Status::PreAuth] {
            let result = completion(&status, &outcome("nope"));

            assert!(matches!(result, Err(ImapError::Protocol(_))));
        }
    }

    #[test]
    fn mailbox_names_are_quoted_and_escaped() {
        assert!(matches!(
            quoted("Sent Items").as_deref(),
            Ok("\"Sent Items\"")
        ));
        assert!(matches!(
            quoted("a\"b\\c").as_deref(),
            Ok("\"a\\\"b\\\\c\"")
        ));
    }

    #[test]
    fn mailbox_names_with_line_breaks_are_refused() {
        assert!(matches!(
            quoted("INBOX\r\nA2 DELETE x"),
            Err(ImapError::Protocol(_))
        ));
    }
}
