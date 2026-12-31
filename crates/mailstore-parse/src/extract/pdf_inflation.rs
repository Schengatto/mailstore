use std::io::{self, Read};

use flate2::read::{DeflateDecoder, ZlibDecoder};

const STREAM_KEYWORD: &[u8] = b"stream";
const ZLIB_HEADER_BYTES: usize = 2;

pub(super) fn inflates_within(pdf: &[u8], budget: u64) -> bool {
    let mut remaining = budget;
    stream_bodies(pdf).all(|body| {
        let left = remaining.checked_sub(inflated_length(body, remaining));
        remaining = left.unwrap_or_default();
        left.is_some()
    })
}

fn stream_bodies(pdf: &[u8]) -> impl Iterator<Item = &[u8]> {
    pdf.windows(STREAM_KEYWORD.len())
        .enumerate()
        .filter(|(_, window)| *window == STREAM_KEYWORD)
        .filter_map(|(start, _)| {
            let rest = pdf.get(start + STREAM_KEYWORD.len()..)?;
            rest.strip_prefix(b"\r\n")
                .or_else(|| rest.strip_prefix(b"\n"))
        })
}

fn inflated_length(body: &[u8], budget: u64) -> u64 {
    let zlib_length = drained_length(ZlibDecoder::new(body), budget);
    if zlib_length > 0 {
        return zlib_length;
    }
    let deflated = body.get(ZLIB_HEADER_BYTES..).unwrap_or_default();
    drained_length(DeflateDecoder::new(deflated), budget)
}

fn drained_length(decoder: impl Read, budget: u64) -> u64 {
    let ceiling = budget.saturating_add(1);
    let mut bounded = decoder.take(ceiling);
    let _ = io::copy(&mut bounded, &mut io::sink());
    ceiling - bounded.limit()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::ZlibEncoder;

    use super::inflates_within;

    fn pdf_with_streams(count: usize, inflated_bytes: usize) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&vec![b'a'; inflated_bytes]).unwrap();
        let body = encoder.finish().unwrap();
        let stream = [b"stream\r\n".as_slice(), &body, b"\nendstream\n"].concat();
        stream.repeat(count)
    }

    #[test]
    fn streams_within_the_budget_are_accepted() {
        assert!(inflates_within(&pdf_with_streams(2, 100), 200));
    }

    #[test]
    fn streams_adding_up_above_the_budget_are_rejected() {
        assert!(!inflates_within(&pdf_with_streams(3, 100), 200));
    }

    #[test]
    fn a_single_oversized_stream_is_rejected() {
        assert!(!inflates_within(&pdf_with_streams(1, 1 << 20), 1024));
    }

    #[test]
    fn a_broken_zlib_header_does_not_hide_the_deflate_data() {
        let mut pdf = pdf_with_streams(1, 4096);
        if let Some(header) = pdf.get_mut(b"stream\r\n".len()) {
            *header = 0;
        }
        assert!(!inflates_within(&pdf, 1024));
    }
}
