use std::fmt::{self, Write};
use std::io::{BufReader, Cursor, Read};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, Event};
use zip::ZipArchive;

use super::capped::CappedText;
use super::worker::CancelFlag;
use crate::limits::{MAX_BODY_TEXT_BYTES, MAX_DOCX_XML_BYTES};

const MAIN_PART: &str = "word/document.xml";
const MAX_INPUT_BYTES: usize = 25 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub(super) fn extract(bytes: &[u8], cancel: &CancelFlag) -> String {
    if bytes.len() > MAX_INPUT_BYTES {
        return String::new();
    }
    read_main_part(bytes, MAX_DOCX_XML_BYTES, cancel).unwrap_or_default()
}

fn read_main_part(bytes: &[u8], max_xml_bytes: u64, cancel: &CancelFlag) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    if archive.len() > MAX_ENTRIES {
        return None;
    }
    let entry = archive.by_name(MAIN_PART).ok()?;
    let mut reader = Reader::from_reader(BufReader::new(entry.take(max_xml_bytes)));
    let mut runs = RunCollector {
        text: CappedText::new(MAX_BODY_TEXT_BYTES, cancel.clone()),
        cancel,
        is_inside_run_text: false,
    };
    let outcome = runs.collect(&mut reader);
    let was_cut = runs.text.is_full() || reader.into_inner().into_inner().limit() == 0;
    (outcome.is_ok() || was_cut).then(|| runs.text.into_string())
}

struct RunCollector<'a> {
    text: CappedText,
    cancel: &'a CancelFlag,
    is_inside_run_text: bool,
}

impl RunCollector<'_> {
    fn collect(&mut self, reader: &mut Reader<impl std::io::BufRead>) -> quick_xml::Result<()> {
        let mut event_buffer = Vec::new();
        while !self.cancel.is_cancelled() {
            let event = reader.read_event_into(&mut event_buffer)?;
            if matches!(event, Event::Eof) || self.accept(&event).is_err() {
                return Ok(());
            }
            event_buffer.clear();
        }
        Ok(())
    }

    fn accept(&mut self, event: &Event<'_>) -> fmt::Result {
        match event {
            Event::Start(start) => {
                self.is_inside_run_text = start.local_name().as_ref() == "t";
                Ok(())
            }
            Event::End(end) => self.close(end.local_name().as_ref()),
            Event::Empty(empty) => self.separate(empty.local_name().as_ref()),
            Event::Text(run) if self.is_inside_run_text => {
                self.text.write_str(&run.xml10_content())
            }
            Event::GeneralRef(reference) if self.is_inside_run_text => {
                self.write_reference(reference)
            }
            _ => Ok(()),
        }
    }

    fn close(&mut self, element: &str) -> fmt::Result {
        match element {
            "t" => {
                self.is_inside_run_text = false;
                Ok(())
            }
            "p" => self.text.write_char('\n'),
            _ => Ok(()),
        }
    }

    fn separate(&mut self, element: &str) -> fmt::Result {
        match element {
            "tab" => self.text.write_char('\t'),
            "br" | "cr" | "p" => self.text.write_char('\n'),
            _ => Ok(()),
        }
    }

    fn write_reference(&mut self, reference: &BytesRef<'_>) -> fmt::Result {
        if let Ok(Some(character)) = reference.resolve_char_ref() {
            return self.text.write_char(character);
        }
        let entity = resolve_predefined_entity(reference);
        self.text.write_str(entity.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::{CancelFlag, MAIN_PART, MAX_ENTRIES, MAX_INPUT_BYTES, extract, read_main_part};

    const WORD_XML: &str = "<w:document><w:t>word</w:t></w:document>";

    fn docx(document_xml: &str) -> Vec<u8> {
        docx_with(document_xml, 0, 0)
    }

    fn docx_with(document_xml: &str, extra_entries: usize, extra_bytes: usize) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for index in 0..extra_entries {
            writer.start_file(format!("e{index}"), stored).unwrap();
        }
        writer.start_file("media.bin", stored).unwrap();
        writer.write_all(&vec![0; extra_bytes]).unwrap();
        writer.start_file(MAIN_PART, stored).unwrap();
        writer.write_all(document_xml.as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }

    fn read(document_xml: &str, max_xml_bytes: u64) -> Option<String> {
        read_main_part(&docx(document_xml), max_xml_bytes, &CancelFlag::default())
    }

    #[test]
    fn runs_breaks_and_references_become_plain_text() {
        let xml = "<w:document><w:p><w:r><w:t>caff&#xE8; &amp; t</w:t></w:r><w:r><w:t>ea</w:t>\
                   <w:tab/><w:t>milk</w:t><w:br/></w:r></w:p><w:instrText>HIDDEN</w:instrText>\
                   </w:document>";
        assert_eq!(read(xml, 1024).as_deref(), Some("caffè & tea\tmilk\n\n"));
    }

    #[test]
    fn xml_read_stops_at_the_byte_cap_and_keeps_the_text_read() {
        let xml = format!("<w:document>{}", "<w:t>word </w:t>".repeat(100));
        assert_eq!(read(&xml, 36).as_deref(), Some("word wor"));
    }

    #[test]
    fn damaged_xml_gives_nothing() {
        let xml = "<w:document><w:t>word</w:t></w:wrong>";
        assert_eq!(read(xml, 1024), None);
    }

    #[test]
    fn a_cancelled_read_stops_before_the_text() {
        let cancel = CancelFlag::default();
        cancel.cancel();
        assert_eq!(extract(&docx(WORD_XML), &cancel), "");
    }

    #[test]
    fn an_archive_with_too_many_entries_is_refused() {
        let cancel = CancelFlag::default();
        let allowed = docx_with(WORD_XML, MAX_ENTRIES - 2, 0);
        let crowded = docx_with(WORD_XML, MAX_ENTRIES - 1, 0);
        assert_eq!(extract(&allowed, &cancel), "word");
        assert_eq!(extract(&crowded, &cancel), "");
    }

    #[test]
    fn an_oversized_archive_is_not_opened() {
        let bulky = docx_with(WORD_XML, 0, MAX_INPUT_BYTES);
        assert_eq!(extract(&bulky, &CancelFlag::default()), "");
    }
}
