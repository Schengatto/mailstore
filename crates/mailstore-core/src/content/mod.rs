mod attachment;
mod caps;

use std::fmt;
use std::io::Read;

use mailstore_parse::ParsedMail;
use mailstore_store::{MessageRowId, StoreError};

use crate::contained::contained;
use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;

pub use attachment::{AttachmentFile, message_attachment};
pub use caps::{MAX_VIEW_ATTACHMENTS, MAX_VIEW_HTML_BYTES, MAX_VIEW_TEXT_BYTES};
pub use mailstore_parse::AttachmentInfo;

#[derive(Clone, PartialEq, Eq)]
pub struct ContentView {
    pub body_text: String,
    pub text_truncated: bool,
    pub body_html: Option<String>,
    pub html_omitted: bool,
    pub attachments: Vec<AttachmentInfo>,
    pub attachments_omitted: u32,
}

impl fmt::Debug for ContentView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ContentView")
            .field("body_text_bytes", &self.body_text.len())
            .field("text_truncated", &self.text_truncated)
            .field("body_html_bytes", &self.body_html.as_ref().map(String::len))
            .field("html_omitted", &self.html_omitted)
            .field("attachments", &self.attachments.len())
            .field("attachments_omitted", &self.attachments_omitted)
            .finish()
    }
}

pub fn read_message(access: &ArchiveAccess<'_>, id: MessageRowId) -> Result<Vec<u8>, CoreError> {
    let message = access
        .catalog()?
        .message_ref(id)?
        .ok_or(CoreError::MessageNotFound)?;
    let mut raw = Vec::new();
    access
        .blobs()
        .open(&message)?
        .read_to_end(&mut raw)
        .map_err(StoreError::from_read_error)?;
    Ok(raw)
}

pub async fn message_content(raw: Vec<u8>) -> Result<ContentView, CoreError> {
    let content = contained(move || ParsedMail::parse(&raw).content()).await?;
    Ok(caps::apply_caps(content))
}
