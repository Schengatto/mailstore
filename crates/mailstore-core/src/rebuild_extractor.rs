use std::cell::Cell;
use std::io::{self, Read};
use std::time::{Duration, Instant};

use mailstore_parse::ParsedMail;
use mailstore_store::{MessageText, TextExtractor};

use crate::attachment_text::attachment_text;
use crate::mime_analyzer::analyze_with;

#[derive(Clone, Copy)]
pub(crate) struct Allowance {
    free_per_message: Duration,
    total: Duration,
}

pub(crate) const REBUILD_ALLOWANCE: Allowance = Allowance {
    free_per_message: Duration::from_secs(1),
    total: Duration::from_secs(10 * 60),
};

pub(crate) struct RebuildExtractor {
    allowance: Allowance,
    spent: Cell<Duration>,
}

impl RebuildExtractor {
    pub(crate) fn new(allowance: Allowance) -> Self {
        Self {
            allowance,
            spent: Cell::new(Duration::ZERO),
        }
    }

    fn budgeted_attachment_text(&self, mail: &ParsedMail<'_>) -> String {
        if self.spent.get() >= self.allowance.total {
            return String::new();
        }
        let started = Instant::now();
        let text = attachment_text(mail);
        let slow = started
            .elapsed()
            .saturating_sub(self.allowance.free_per_message);
        self.spent.set(self.spent.get().saturating_add(slow));
        text
    }
}

impl TextExtractor for RebuildExtractor {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText> {
        let mut raw = Vec::new();
        message.read_to_end(&mut raw)?;
        Ok(analyze_with(&raw, |mail| self.budgeted_attachment_text(mail)).1)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mailstore_store::TextExtractor;

    use super::{Allowance, RebuildExtractor};

    const RAW: &[u8] = b"Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain\r\n\r\nbody\r\n\
--b\r\nContent-Type: text/plain\r\n\
Content-Disposition: attachment; filename=\"a.txt\"\r\n\r\nlighthouse\r\n--b--\r\n";

    #[cfg(test)]
    fn attachment_texts(free_per_message: Duration) -> [String; 2] {
        let extractor = RebuildExtractor::new(Allowance {
            free_per_message,
            total: Duration::from_nanos(1),
        });
        [(), ()].map(|()| {
            let text = extractor.extract(&mut &RAW[..]).unwrap();
            assert_eq!(text.subject, "s");
            text.attachments_text
        })
    }

    #[test]
    fn a_spent_allowance_indexes_the_rest_without_attachment_text() {
        let texts = attachment_texts(Duration::ZERO);

        assert_eq!(texts, ["lighthouse", ""]);
    }

    #[test]
    fn time_within_the_free_share_of_a_message_is_not_charged() {
        let texts = attachment_texts(Duration::from_secs(60));

        assert_eq!(texts, ["lighthouse", "lighthouse"]);
    }
}
