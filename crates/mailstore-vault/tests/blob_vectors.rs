use std::io::Read;

use mailstore_vault::{ArchiveId, BlobReader, Dek, derive_subkeys};

const MESSAGE: &[u8] = b"From: a@example.com\r\n\r\nhello\r\n";
const GOLDEN_BLOB_LEN: usize = 79;

#[test]
fn golden_blob_v1_decodes() {
    let dek = Dek::from_bytes(&core::array::from_fn(|index| index as u8));
    let archive_id = ArchiveId::from_bytes(core::array::from_fn(|index| 0xa0 + index as u8));
    let subkeys = derive_subkeys(&dek, &archive_id).unwrap();
    let file = base16ct::lower::decode_vec(include_str!("vectors/blob-v1.hex").trim_end()).unwrap();
    assert_eq!(file.len(), GOLDEN_BLOB_LEN);
    assert_eq!(&file[..5], b"MSBE\x01");
    let mut message = Vec::new();
    BlobReader::encrypted(&file[..], &subkeys, &archive_id)
        .unwrap()
        .read_to_end(&mut message)
        .unwrap();
    assert_eq!(message, MESSAGE);
}
