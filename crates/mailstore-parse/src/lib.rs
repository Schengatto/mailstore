mod attachments;
mod body;
mod charset;
mod headers;
mod limits;
mod parsed_mail;

pub use attachments::AttachmentInfo;
pub use charset::decode_text;
pub use limits::{MAX_BODY_TEXT_BYTES, MAX_INLINED_BYTES};
pub use parsed_mail::{MessageSummary, ParsedMail};
