mod common;

use common::exercise;
use mailstore_parse::MAX_BODY_TEXT_BYTES;

const FIXTURES: [&[u8]; 4] = [
    include_bytes!("fixtures/inline_image_related.eml"),
    include_bytes!("fixtures/mixed_attachments.eml"),
    include_bytes!("fixtures/multipart_alternative.eml"),
    include_bytes!("fixtures/simple_plain.eml"),
];
const SEEDS: [u64; 3] = [
    0x9E37_79B9_7F4A_7C15,
    0xD1B5_4A32_D192_ED03,
    0x2545_F491_4F6C_DD1D,
];
const MUTATIONS_PER_SEED: usize = 2000;
const MAX_MUTATIONS_PER_MUTANT: usize = 4;
const MAX_SLICE_LENGTH: usize = 64;

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        let bound = bound.max(1) as u64;
        (self.next() % bound) as usize
    }
}

fn mutate(original: &[u8], random: &mut XorShift64) -> Vec<u8> {
    let mut bytes = original.to_vec();
    for _ in 0..=random.below(MAX_MUTATIONS_PER_MUTANT) {
        apply_one_mutation(&mut bytes, random);
    }
    bytes
}

fn apply_one_mutation(bytes: &mut Vec<u8>, random: &mut XorShift64) {
    if bytes.is_empty() {
        return;
    }
    let position = random.below(bytes.len());
    match random.below(5) {
        0 => bytes[position] ^= 1 << random.below(8),
        1 => bytes.insert(position, random.next().to_le_bytes()[0]),
        2 => {
            bytes.remove(position);
        }
        3 => bytes.truncate(position),
        _ => {
            let end = (position + 1 + random.below(MAX_SLICE_LENGTH)).min(bytes.len());
            let copy = bytes[position..end].to_vec();
            bytes.splice(position..position, copy);
        }
    }
}

fn assert_attachment_indexes_are_sequential(observed: &common::Observation) {
    let sequential = observed
        .attachments
        .iter()
        .enumerate()
        .all(|(position, info)| info.index == position);
    assert!(sequential);
    assert_eq!(observed.content.attachments, observed.attachments);
    let has_listed = !observed.attachments.is_empty();
    assert_eq!(observed.first_attachment_bytes.is_some(), has_listed);
    assert_eq!(observed.last_attachment_bytes.is_some(), has_listed);
    assert!(observed.summary.body_text.len() <= MAX_BODY_TEXT_BYTES);
}

#[test]
fn mutated_messages_never_panic() {
    let mut processed = 0;
    for fixture in FIXTURES {
        for seed in SEEDS {
            let mut random = XorShift64(seed);
            for _ in 0..MUTATIONS_PER_SEED {
                let mutant = mutate(fixture, &mut random);
                let observed = exercise(&mutant);
                assert_attachment_indexes_are_sequential(&observed);
                processed += 1;
            }
        }
    }
    assert_eq!(processed, FIXTURES.len() * SEEDS.len() * MUTATIONS_PER_SEED);
}
