use std::io::{self, ErrorKind, Read, Write};

use aead_stream::DecryptorBE32;
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::Payload;
use mailstore_vault::{ArchiveId, BlobReader, BlobWriter, Dek, VaultError, derive_subkeys};
use secrecy::ExposeSecret;
use support::{
    CHUNK, HEADER, assert_corrupted, assert_failure_is_sticky, assert_truncated,
    exact_multiple_message, is_corrupted, is_truncated, known_archive_id, known_subkeys,
    multi_chunk_file, noise, open, open_with, plaintext_file, seal, vault_error,
};

#[cfg(test)]
mod support {
    use std::io::{self, Read, Write};

    use mailstore_vault::{
        ArchiveId, BlobReader, BlobWriter, Dek, Subkeys, VaultError, derive_subkeys,
    };

    pub const CHUNK: usize = 65552;
    pub const HEADER: usize = 24;

    pub fn known_subkeys() -> Subkeys {
        derive_subkeys(&known_dek(), &known_archive_id()).unwrap()
    }

    fn known_dek() -> Dek {
        Dek::from_bytes(&core::array::from_fn(|index| index as u8))
    }

    pub fn known_archive_id() -> ArchiveId {
        ArchiveId::from_bytes(core::array::from_fn(|index| 0xa0 + index as u8))
    }

    pub fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect()
    }

    pub fn seal(message: &[u8]) -> Vec<u8> {
        let mut writer =
            BlobWriter::encrypted(Vec::new(), &known_subkeys(), &known_archive_id()).unwrap();
        writer.write_all(message).unwrap();
        writer.finish().unwrap()
    }

    pub fn plaintext_file(message: &[u8]) -> Vec<u8> {
        let mut writer = BlobWriter::plaintext(Vec::new()).unwrap();
        writer.write_all(message).unwrap();
        writer.finish().unwrap()
    }

    pub fn open_with(
        file: &[u8],
        subkeys: &Subkeys,
        archive_id: &ArchiveId,
    ) -> io::Result<Vec<u8>> {
        let mut reader = BlobReader::encrypted(file, subkeys, archive_id)?;
        let mut message = Vec::new();
        reader.read_to_end(&mut message)?;
        Ok(message)
    }

    pub fn open(file: &[u8]) -> io::Result<Vec<u8>> {
        open_with(file, &known_subkeys(), &known_archive_id())
    }

    pub fn vault_error(err: &io::Error) -> &VaultError {
        err.get_ref().unwrap().downcast_ref().unwrap()
    }

    pub fn assert_corrupted(file: &[u8]) {
        let err = open(file).unwrap_err();
        assert!(matches!(vault_error(&err), VaultError::BlobCorrupted));
    }

    pub fn assert_truncated(file: &[u8]) {
        let err = open(file).unwrap_err();
        assert!(matches!(vault_error(&err), VaultError::BlobTruncated));
    }

    pub fn multi_chunk_file() -> Vec<u8> {
        seal(&noise(300_000, 7))
    }

    fn streamed_frame_len(message: &[u8]) -> usize {
        let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3).unwrap();
        encoder.write_all(message).unwrap();
        encoder.finish().unwrap().len()
    }

    pub fn exact_multiple_message() -> Vec<u8> {
        (131_072 - 64..=131_072)
            .map(|len| noise(len, 11))
            .find(|message| streamed_frame_len(message) == 131_072)
            .unwrap()
    }

    fn error_of_retried_read(file: &[u8]) -> (io::Error, io::Error) {
        let mut reader =
            BlobReader::encrypted(file, &known_subkeys(), &known_archive_id()).unwrap();
        let first = reader.read_to_end(&mut Vec::new()).unwrap_err();
        let second = reader.read(&mut [0u8; 64]).unwrap_err();
        (first, second)
    }

    pub fn assert_failure_is_sticky(file: &[u8], expected: fn(&VaultError) -> bool) {
        let (first, second) = error_of_retried_read(file);
        assert!(expected(vault_error(&first)));
        assert!(expected(vault_error(&second)));
    }

    pub fn is_corrupted(error: &VaultError) -> bool {
        matches!(error, VaultError::BlobCorrupted)
    }

    pub fn is_truncated(error: &VaultError) -> bool {
        matches!(error, VaultError::BlobTruncated)
    }
}

#[test]
fn empty_message_round_trips() {
    let file = seal(b"");
    assert_eq!(open(&file).unwrap(), b"");
    assert_eq!(&file[..5], b"MSBE\x01");
    assert_eq!(
        file.len(),
        HEADER + zstd::encode_all(&b""[..], 3).unwrap().len() + 16
    );
}

#[test]
fn single_chunk_round_trips() {
    let message = noise(1000, 1);
    let file = seal(&message);
    assert_eq!(open(&file).unwrap(), message);
    assert!(file.len() < HEADER + CHUNK);
}

#[test]
fn multi_chunk_round_trips() {
    let message = noise(300_000, 7);
    let file = seal(&message);
    assert_eq!(open(&file).unwrap(), message);
    assert!(file.len() > HEADER + 4 * CHUNK);
}

#[test]
fn exact_chunk_multiple_round_trips_and_ends_with_empty_last_chunk() {
    let message = exact_multiple_message();
    let file = seal(&message);
    assert_eq!(open(&file).unwrap(), message);
    assert_eq!(file.len(), HEADER + 2 * CHUNK + 16);
}

#[test]
fn file_decrypts_with_reference_stream_construction() {
    let message = noise(1000, 3);
    let file = seal(&message);
    let subkeys = known_subkeys();
    let nonce_prefix: [u8; 19] = file[5..HEADER].try_into().unwrap();
    let associated_data = [&b"mailstore-blob/v1/"[..], known_archive_id().as_bytes()].concat();
    let decryptor = DecryptorBE32::<XChaCha20Poly1305>::new(
        subkeys.blob_key().expose_secret().into(),
        &nonce_prefix.into(),
    );
    let compressed = decryptor
        .decrypt_last(Payload {
            msg: &file[HEADER..],
            aad: &associated_data,
        })
        .unwrap();
    assert_eq!(zstd::decode_all(&compressed[..]).unwrap(), message);
}

#[test]
fn bit_flip_is_rejected() {
    let mut file = multi_chunk_file();
    file[HEADER + 100] ^= 1;
    assert_corrupted(&file);
}

#[test]
fn chunk_reorder_is_rejected() {
    let mut file = multi_chunk_file();
    let first = file[HEADER..HEADER + CHUNK].to_vec();
    let second = file[HEADER + CHUNK..HEADER + 2 * CHUNK].to_vec();
    file[HEADER..HEADER + CHUNK].copy_from_slice(&second);
    file[HEADER + CHUNK..HEADER + 2 * CHUNK].copy_from_slice(&first);
    assert_corrupted(&file);
}

#[test]
fn truncated_after_full_chunk_is_rejected() {
    let exact = seal(&exact_multiple_message());
    assert_truncated(&exact[..HEADER + 2 * CHUNK]);
    assert_truncated(&multi_chunk_file()[..HEADER + CHUNK]);
}

#[test]
fn truncated_inside_last_chunk_is_rejected() {
    let file = seal(&noise(1000, 1));
    assert_corrupted(&file[..file.len() - 1]);
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut file = seal(&noise(1000, 1));
    file.push(0);
    assert_corrupted(&file);
}

#[test]
fn short_header_is_truncated() {
    for file in [&b""[..], &b"MSBE\x01"[..]] {
        let err = BlobReader::encrypted(file, &known_subkeys(), &known_archive_id())
            .err()
            .unwrap();
        assert!(matches!(vault_error(&err), VaultError::BlobTruncated));
    }
}

#[test]
fn bad_magic_is_rejected() {
    let mut file = seal(b"hello");
    file[0] = b'X';
    assert_corrupted(&file);
}

#[test]
fn unknown_version_is_rejected() {
    let mut file = seal(b"hello");
    file[4] = 2;
    let err = open(&file).unwrap_err();
    assert!(matches!(
        vault_error(&err),
        VaultError::UnsupportedBlobVersion(2)
    ));
}

#[test]
fn wrong_key_is_rejected() {
    let file = seal(b"hello");
    let other = derive_subkeys(&Dek::from_bytes(&[7; 32]), &known_archive_id()).unwrap();
    let err = open_with(&file, &other, &known_archive_id()).unwrap_err();
    assert!(matches!(vault_error(&err), VaultError::BlobCorrupted));
}

#[test]
fn wrong_archive_id_is_rejected() {
    let file = seal(b"hello");
    let other = ArchiveId::from_bytes([9; 16]);
    let err = open_with(&file, &known_subkeys(), &other).unwrap_err();
    assert!(matches!(vault_error(&err), VaultError::BlobCorrupted));
}

#[test]
fn writer_dropped_without_finish_reads_as_truncated() {
    let mut file = Vec::new();
    let mut writer =
        BlobWriter::encrypted(&mut file, &known_subkeys(), &known_archive_id()).unwrap();
    writer.write_all(&noise(1000, 1)).unwrap();
    drop(writer);
    assert_truncated(&file);
}

#[test]
fn two_seals_of_same_message_differ() {
    let message = noise(1000, 1);
    assert_ne!(seal(&message), seal(&message));
}

#[test]
fn bit_flip_in_single_last_chunk_stays_failed_on_retry() {
    let mut file = seal(&noise(1000, 1));
    file[HEADER + 10] ^= 1;
    assert_failure_is_sticky(&file, is_corrupted);
}

#[test]
fn bit_flip_in_last_chunk_of_multi_chunk_blob_stays_failed_on_retry() {
    let mut file = multi_chunk_file();
    let last = file.len() - 5;
    file[last] ^= 1;
    assert_failure_is_sticky(&file, is_corrupted);
}

#[test]
fn trailing_bytes_stay_failed_on_retry() {
    let mut file = seal(&noise(1000, 1));
    file.push(0);
    assert_failure_is_sticky(&file, is_corrupted);
}

#[test]
fn truncation_stays_failed_on_retry() {
    let exact = seal(&exact_multiple_message());
    assert_failure_is_sticky(&exact[..HEADER + 2 * CHUNK], is_truncated);
    assert_failure_is_sticky(&multi_chunk_file()[..HEADER + CHUNK], is_truncated);
}

#[test]
fn corruption_errors_have_invalid_data_kind() {
    let mut file = seal(&noise(1000, 1));
    file[HEADER + 10] ^= 1;
    assert_eq!(open(&file).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn truncation_errors_have_invalid_data_kind() {
    let file = multi_chunk_file();
    assert_eq!(
        open(&file[..HEADER + CHUNK]).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn plaintext_round_trips_and_is_bare_zstd() {
    let message = noise(300_000, 5);
    let mut writer = BlobWriter::plaintext(Vec::new()).unwrap();
    writer.write_all(&message).unwrap();
    let file = writer.finish().unwrap();
    assert_eq!(&file[..4], &[0x28, 0xb5, 0x2f, 0xfd]);
    assert_eq!(zstd::decode_all(&file[..]).unwrap(), message);
    let mut round_trip = Vec::new();
    BlobReader::plaintext(&file[..])
        .unwrap()
        .read_to_end(&mut round_trip)
        .unwrap();
    assert_eq!(round_trip, message);
}

#[test]
fn encrypted_blob_read_as_plaintext_fails() {
    let file = seal(&noise(5000, 21));
    let mut output = Vec::new();
    let err = BlobReader::plaintext(&file[..])
        .and_then(|mut reader| reader.read_to_end(&mut output))
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Other);
}

#[test]
fn short_plaintext_blob_read_as_encrypted_is_truncated() {
    let file = plaintext_file(b"");
    assert!(file.len() < HEADER);
    let mut output = Vec::new();
    let err = BlobReader::encrypted(&file[..], &known_subkeys(), &known_archive_id())
        .and_then(|mut reader| reader.read_to_end(&mut output))
        .unwrap_err();
    assert!(matches!(vault_error(&err), VaultError::BlobTruncated));
}

#[test]
fn plaintext_reader_rejects_empty_and_cut_files() {
    let full = plaintext_file(&noise(1000, 23));
    let cut = &full[..full.len() - 1];
    for file in [&b""[..], cut] {
        let mut output = Vec::new();
        let err = BlobReader::plaintext(file)
            .and_then(|mut reader| reader.read_to_end(&mut output))
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
    }
}

struct HeaderThenDiskFailure {
    header: io::Cursor<Vec<u8>>,
}

impl Read for HeaderThenDiskFailure {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.header.read(buf)? {
            0 => Err(io::Error::other("disk gone")),
            count => Ok(count),
        }
    }
}

#[test]
fn io_error_is_returned_unchanged_then_replayed_by_kind() {
    let input = HeaderThenDiskFailure {
        header: io::Cursor::new(seal(b"hello")[..HEADER].to_vec()),
    };
    let mut reader = BlobReader::encrypted(input, &known_subkeys(), &known_archive_id()).unwrap();
    let mut output = Vec::new();
    let first = reader.read_to_end(&mut output).unwrap_err();
    assert!(first.to_string().contains("disk gone"));
    let second = reader.read_to_end(&mut output).unwrap_err();
    assert_eq!(second.kind(), ErrorKind::Other);
}

#[test]
fn plaintext_blob_read_as_encrypted_is_corrupted() {
    let mut writer = BlobWriter::plaintext(Vec::new()).unwrap();
    writer.write_all(&noise(1000, 22)).unwrap();
    let file = writer.finish().unwrap();
    assert!(file.len() >= HEADER);
    let mut output = Vec::new();
    let err = BlobReader::encrypted(&file[..], &known_subkeys(), &known_archive_id())
        .and_then(|mut reader| reader.read_to_end(&mut output))
        .unwrap_err();
    assert!(matches!(vault_error(&err), VaultError::BlobCorrupted));
}

#[test]
fn header_only_file_is_truncated() {
    let file = seal(b"hello");
    assert_truncated(&file[..HEADER]);
}

#[test]
fn header_plus_partial_tag_is_corrupted() {
    let file = seal(b"hello");
    assert_corrupted(&file[..HEADER + 5]);
}
