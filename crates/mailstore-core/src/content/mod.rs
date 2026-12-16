mod caps;

use std::io::Read;

use mailstore_parse::{AttachmentInfo, ParsedMail};
use mailstore_store::{MessageRowId, StoreError};

use crate::contained::contained;
use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;

pub use caps::{MAX_VIEW_ATTACHMENTS, MAX_VIEW_HTML_BYTES, MAX_VIEW_TEXT_BYTES};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentView {
    pub body_text: String,
    pub text_truncated: bool,
    pub body_html: Option<String>,
    pub html_omitted: bool,
    pub attachments: Vec<AttachmentInfo>,
    pub attachments_omitted: u32,
}

pub fn read_message(access: &ArchiveAccess<'_>, id: MessageRowId) -> Result<Vec<u8>, CoreError> {
    let message = access
        .catalog()?
        .message_ref(id)?
        .ok_or(CoreError::MessageNotFound)?;
    let mut raw = Vec::with_capacity(usize::try_from(message.length).unwrap_or(0));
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
