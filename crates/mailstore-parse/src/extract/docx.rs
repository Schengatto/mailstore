use std::fmt::{self, Write};
use std::io::{BufReader, Cursor, Read};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, Event};
use zip::ZipArchive;

use super::capped::CappedText;
use crate::limits::{MAX_BODY_TEXT_BYTES, MAX_DOCX_XML_BYTES};

const MAIN_PART: &str = "word/document.xml";

pub(super) fn extract(bytes: &[u8]) -> String {
    read_main_part(bytes, MAX_DOCX_XML_BYTES).unwrap_or_default()
}

fn read_main_part(bytes: &[u8], max_xml_bytes: u64) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let entry = archive.by_name(MAIN_PART).ok()?;
    let mut reader = Reader::from_reader(BufReader::new(entry.take(max_xml_bytes)));
    let mut runs = RunCollector {
        text: CappedText::new(MAX_BODY_TEXT_BYTES),
        is_inside_run_text: false,
    };
    let outcome = runs.collect(&mut reader);
    let was_cut = runs.text.is_full() || reader.into_inner().into_inner().limit() == 0;
    (outcome.is_ok() || was_cut).then(|| runs.text.into_string())
}

struct RunCollector {
    text: CappedText,
    is_inside_run_text: bool,
}

impl RunCollector {
    fn collect(&mut self, reader: &mut Reader<impl std::io::BufRead>) -> quick_xml::Result<()> {
        let mut event_buffer = Vec::new();
        loop {
            let event = reader.read_event_into(&mut event_buffer)?;
            if matches!(event, Event::Eof) || self.accept(&event).is_err() {
                return Ok(());
            }
            event_buffer.clear();
        }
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

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::{MAIN_PART, read_main_part};

    fn docx(document_xml: &str) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(MAIN_PART, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(document_xml.as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn runs_breaks_and_references_become_plain_text() {
        let xml = "<w:document><w:p><w:r><w:t>caff&#xE8; &amp; t</w:t></w:r><w:r><w:t>ea</w:t>\
                   <w:tab/><w:t>milk</w:t><w:br/></w:r></w:p><w:instrText>HIDDEN</w:instrText>\
                   </w:document>";
        let text = read_main_part(&docx(xml), 1024);
        assert_eq!(text.as_deref(), Some("caffè & tea\tmilk\n\n"));
    }

    #[test]
    fn xml_read_stops_at_the_byte_cap_and_keeps_the_text_read() {
        let xml = format!("<w:document>{}", "<w:t>word </w:t>".repeat(100));
        let text = read_main_part(&docx(&xml), 36).unwrap();
        assert_eq!(text, "word wor");
    }

    #[test]
    fn damaged_xml_gives_nothing() {
        let xml = "<w:document><w:t>word</w:t></w:wrong>";
        assert_eq!(read_main_part(&docx(xml), 1024), None);
    }
}
