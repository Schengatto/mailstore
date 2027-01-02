use std::io::{Read, Write};

use mailstore_vault::{ArchiveId, BlobReader, BlobWriter, Dek, derive_subkeys};
use sha2::{Digest, Sha256};

const PIECE_LEN: usize = 1_048_576;
const PIECE_COUNT: u64 = 100;

fn noise(len: usize, seed: u64) -> Vec<u8> {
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

#[test]
fn hundred_megabyte_message_round_trips() {
    let dek = Dek::from_bytes(&core::array::from_fn(|index| index as u8));
    let archive_id = ArchiveId::from_bytes(core::array::from_fn(|index| 0xa0 + index as u8));
    let subkeys = derive_subkeys(&dek, &archive_id).unwrap();

    let mut written_digest = Sha256::new();
    let mut writer = BlobWriter::encrypted(Vec::new(), &subkeys, &archive_id).unwrap();
    for seed in 1..=PIECE_COUNT {
        let piece = noise(PIECE_LEN, seed);
        written_digest.update(&piece);
        writer.write_all(&piece).unwrap();
    }
    let file = writer.finish().unwrap();

    let mut read_digest = Sha256::new();
    let mut total = 0usize;
    let mut reader = BlobReader::encrypted(&file[..], &subkeys, &archive_id).unwrap();
    let mut buffer = vec![0u8; PIECE_LEN];
    loop {
        let count = reader.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        read_digest.update(&buffer[..count]);
        total += count;
    }

    assert_eq!(total, 104_857_600);
    assert_eq!(read_digest.finalize(), written_digest.finalize());
}
