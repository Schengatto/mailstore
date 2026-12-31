mod attachments;
mod body;
mod charset;
mod cid;
mod content;
mod extract;
mod headers;
mod limits;
mod parsed_mail;

pub use attachments::AttachmentInfo;
pub use charset::decode_text;
pub use content::MessageContent;
pub use extract::extract_attachment_text;
pub use limits::{MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, MAX_INLINED_BYTES};
pub use parsed_mail::{MailSummary, ParsedMail};
