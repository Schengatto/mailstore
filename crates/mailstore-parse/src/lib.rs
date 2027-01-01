mod attachments;
mod body;
mod charset;
mod cid;
mod content;
mod extract;
mod file_name;
mod headers;
mod limits;
mod parsed_mail;

pub use attachments::AttachmentInfo;
pub use charset::decode_text;
pub use content::MessageContent;
pub use extract::{extract_attachment_text, extract_attachment_text_within, is_extractable};
pub use file_name::safe_file_name;
pub use limits::{MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, MAX_INLINED_BYTES};
pub use parsed_mail::{MailSummary, ParsedMail};
