use std::fmt;
use std::io;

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
        Ok(InvokeResponseBody::Raw(frame(&header, bytes)?))
    }
}

fn frame(header: &[u8], mut bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    let prefix = length_prefix(header.len())?;
    bytes.reserve_exact(LENGTH_PREFIX_BYTES + header.len());
    bytes.splice(0..0, prefix.into_iter().chain(header.iter().copied()));
    Ok(bytes)
}

fn length_prefix(header_length: usize) -> io::Result<[u8; LENGTH_PREFIX_BYTES]> {
    u32::try_from(header_length)
        .map(u32::to_le_bytes)
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::{frame, length_prefix};

    #[test]
    fn frame_is_length_header_and_bytes() {
        let framed = frame(b"{}", vec![7, 8]).unwrap();

        assert_eq!(framed, [2, 0, 0, 0, b'{', b'}', 7, 8]);
    }

    #[test]
    fn a_header_longer_than_the_prefix_can_tell_is_an_error() {
        let too_long = usize::try_from(u64::from(u32::MAX) + 1).unwrap();

        assert!(length_prefix(too_long).is_err());
    }
}
