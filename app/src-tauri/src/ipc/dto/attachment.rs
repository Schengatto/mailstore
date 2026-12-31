use std::fmt;

use mailstore_core::AttachmentFile;
use serde::Serialize;
use specta::datatype::DataType;
use specta::{Type, Types};
use tauri::ipc::{InvokeResponseBody, IpcResponse};

const LENGTH_PREFIX_BYTES: usize = 4;

#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentHeader {
    pub file_name: String,
    pub content_type: String,
}

impl fmt::Debug for AttachmentHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttachmentHeader")
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct AttachmentPayload(AttachmentFile);

impl From<AttachmentFile> for AttachmentPayload {
    fn from(attachment: AttachmentFile) -> Self {
        Self(attachment)
    }
}

impl Type for AttachmentPayload {
    fn definition(_types: &mut Types) -> DataType {
        DataType::Reference(specta_typescript::define("ArrayBuffer"))
    }
}

impl IpcResponse for AttachmentPayload {
    fn body(self) -> tauri::Result<InvokeResponseBody> {
        let AttachmentFile {
            file_name,
            content_type,
            bytes,
        } = self.0;
        let header = serde_json::to_vec(&AttachmentHeader {
            file_name,
            content_type,
        })?;
        Ok(InvokeResponseBody::Raw(frame(&header, &bytes)))
    }
}

fn frame(header: &[u8], bytes: &[u8]) -> Vec<u8> {
    let header_length = u32::try_from(header.len()).unwrap_or(u32::MAX);
    let mut framed = Vec::with_capacity(LENGTH_PREFIX_BYTES + header.len() + bytes.len());
    framed.extend_from_slice(&header_length.to_le_bytes());
    framed.extend_from_slice(header);
    framed.extend_from_slice(bytes);
    framed
}
