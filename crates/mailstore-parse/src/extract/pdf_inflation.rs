use std::io::{self, Read};

use flate2::read::{DeflateDecoder, ZlibDecoder};

use super::worker::CancelFlag;

const STREAM_KEYWORD: &[u8] = b"stream";
const ZLIB_HEADER_BYTES: usize = 2;

pub(super) fn inflates_within(pdf: &[u8], budget: u64, cancel: &CancelFlag) -> bool {
    let mut remaining = budget;
    stream_bodies(pdf).all(|body| {
        if cancel.is_cancelled() {
            return false;
        }
        let left = remaining.checked_sub(inflated_length(body, remaining));
        remaining = left.unwrap_or_default();
        left.is_some()
    })
}

fn stream_bodies(pdf: &[u8]) -> impl Iterator<Item = &[u8]> {
    pdf.windows(STREAM_KEYWORD.len())
        .enumerate()
        .filter(|(_, window)| *window == STREAM_KEYWORD)
        .filter_map(|(start, _)| body_after_keyword(pdf.get(start + STREAM_KEYWORD.len()..)?))
}

fn body_after_keyword(rest: &[u8]) -> Option<&[u8]> {
    let padding = rest
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let line_end = rest.get(padding..)?;
    line_end
        .strip_prefix(b"\r\n")
        .or_else(|| line_end.strip_prefix(b"\n"))
        .or_else(|| line_end.strip_prefix(b"\r"))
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

    use super::{CancelFlag, inflates_within};

    fn pdf_with_streams(opening: &str, count: usize, inflated_bytes: usize) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&vec![b'a'; inflated_bytes]).unwrap();
        let body = encoder.finish().unwrap();
        let stream = [opening.as_bytes(), &body, b"\nendstream\n"].concat();
        stream.repeat(count)
    }

    fn is_accepted(pdf: &[u8], budget: u64) -> bool {
        inflates_within(pdf, budget, &CancelFlag::default())
    }

    #[test]
    fn streams_within_the_budget_are_accepted() {
        assert!(is_accepted(&pdf_with_streams("stream\r\n", 2, 100), 200));
    }

    #[test]
    fn streams_adding_up_above_the_budget_are_rejected() {
        assert!(!is_accepted(&pdf_with_streams("stream\n", 3, 100), 200));
    }

    #[test]
    fn every_line_end_that_lopdf_accepts_is_measured() {
        for opening in ["stream\r", "stream \n", "stream\t \r\n", "stream  \r"] {
            let pdf = pdf_with_streams(opening, 1, 1 << 20);
            assert!(!is_accepted(&pdf, 1024), "{opening:?}");
        }
    }

    #[test]
    fn a_broken_zlib_header_does_not_hide_the_deflate_data() {
        let mut pdf = pdf_with_streams("stream\n", 1, 4096);
        if let Some(header) = pdf.get_mut(b"stream\n".len()) {
            *header = 0;
        }
        assert!(!is_accepted(&pdf, 1024));
    }

    #[test]
    fn a_cancelled_scan_stops() {
        let cancel = CancelFlag::default();
        cancel.cancel();
        let pdf = pdf_with_streams("stream\n", 1, 10);
        assert!(!inflates_within(&pdf, 1024, &cancel));
    }
}
