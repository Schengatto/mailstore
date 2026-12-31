mod attachments;
mod body;
mod charset;
mod cid;
mod content;
mod file_name;
mod headers;
mod limits;
mod parsed_mail;

pub use attachments::AttachmentInfo;
pub use charset::decode_text;
pub use content::MessageContent;
pub use file_name::safe_file_name;
pub use limits::{MAX_BODY_TEXT_BYTES, MAX_INLINED_BYTES};
pub use parsed_mail::{MailSummary, ParsedMail};
