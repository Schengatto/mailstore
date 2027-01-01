use std::fmt;

use pdf_extract::ConvertToFmt;

use super::worker::CancelFlag;

pub(super) struct CappedText {
    text: String,
    max_bytes: usize,
    is_full: bool,
    cancel: CancelFlag,
}

impl CappedText {
    pub(super) const fn new(max_bytes: usize, cancel: CancelFlag) -> Self {
        Self {
            text: String::new(),
            max_bytes,
            is_full: false,
            cancel,
        }
    }

    pub(super) const fn is_full(&self) -> bool {
        self.is_full
    }

    pub(super) fn into_string(self) -> String {
        self.text
    }
}

impl fmt::Write for CappedText {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        if self.cancel.is_cancelled() {
            return Err(fmt::Error);
        }
        let room = self.max_bytes - self.text.len();
        if piece.len() <= room {
            self.text.push_str(piece);
            return Ok(());
        }
        let kept = piece.get(..piece.floor_char_boundary(room));
        self.text.push_str(kept.unwrap_or_default());
        self.is_full = true;
        Err(fmt::Error)
    }
}

impl<'a> ConvertToFmt for &'a mut CappedText {
    type Writer = &'a mut CappedText;

    fn convert(self) -> Self::Writer {
        self
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use super::{CancelFlag, CappedText};

    fn capped_at_four_bytes() -> CappedText {
        CappedText::new(4, CancelFlag::default())
    }

    #[test]
    fn text_is_cut_on_a_char_boundary_and_reports_full() {
        let mut text = capped_at_four_bytes();
        assert!(text.write_str("ab").is_ok());
        assert!(text.write_str("cè").is_err());
        assert!(text.is_full());
        assert_eq!(text.into_string(), "abc");
    }

    #[test]
    fn text_within_the_cap_is_kept_whole() {
        let mut text = capped_at_four_bytes();
        assert!(text.write_str("note").is_ok());
        assert!(!text.is_full());
        assert_eq!(text.into_string(), "note");
    }

    #[test]
    fn a_cancelled_text_refuses_further_writes() {
        let cancel = CancelFlag::default();
        let mut text = CappedText::new(4, cancel.clone());
        cancel.cancel();
        assert!(text.write_str("no").is_err());
        assert!(!text.is_full());
        assert_eq!(text.into_string(), "");
    }
}
