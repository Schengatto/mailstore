use std::io::{Cursor, Write};

use mailstore_parse::{MAX_BODY_TEXT_BYTES, extract_attachment_text};
use zip::ZipWriter;
use zip::result::ZipResult;
use zip::write::SimpleFileOptions;

const DOCX_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const PDF_TYPE: &str = "application/pdf";
const GENERIC_TYPE: &str = "application/octet-stream";

const TXT: &[u8] = include_bytes!("fixtures/extract/sample.txt");
const HTML: &[u8] = include_bytes!("fixtures/extract/sample.html");
const DOCX: &[u8] = include_bytes!("fixtures/extract/sample.docx");
const PDF: &[u8] = include_bytes!("fixtures/extract/sample.pdf");

const PAGE_CONTENT: &str = "BT /F1 12 Tf 72 720 Td (walnut) Tj ET /Fm0 Do";
const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
const RESOURCES: &str = "<< /Font << /F1 5 0 R >> /XObject << /Fm0 6 0 R >> >>";

fn stream_object(dictionary: &str, content: &str) -> String {
    let length = content.len();
    format!("<< {dictionary} /Length {length} >>\nstream\n{content}\nendstream")
}

fn pdf_document(objects: &[String]) -> Vec<u8> {
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = String::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    let size = objects.len() + 1;
    pdf.push_str(&format!("xref\n0 {size}\n0000000000 65535 f \n{offsets}"));
    pdf.push_str(&format!("trailer\n<< /Size {size} /Root 1 0 R >>\n"));
    pdf.push_str(&format!("startxref\n{xref}\n%%EOF\n"));
    pdf.into_bytes()
}

fn pdf_with_form(pages_parent: &str, form_content: &str) -> Vec<u8> {
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>";
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 612 792]";
    pdf_document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [3 0 R] /Count 1 /Resources {RESOURCES} {pages_parent} >>"),
        page.to_owned(),
        stream_object("", PAGE_CONTENT),
        FONT.to_owned(),
        stream_object(form, form_content),
    ])
}

fn docx_with_padding(padding_chunks: usize, chunk: &str) -> ZipResult<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer.start_file("word/document.xml", SimpleFileOptions::default())?;
    writer.write_all(b"<w:document>")?;
    for _ in 0..padding_chunks {
        writer.write_all(chunk.as_bytes())?;
    }
    writer.write_all(b"<w:t>tail</w:t></w:document>")?;
    Ok(writer.finish()?.into_inner())
}

#[test]
fn plain_text_is_extracted() {
    let text = extract_attachment_text("sample.txt", "text/plain", TXT);
    assert_eq!(text, "Plain note about the lighthouse.\n");
}

#[test]
fn declared_charset_decodes_plain_text() {
    let text = extract_attachment_text("note.txt", "text/plain; charset=windows-1252", b"caff\xE8");
    assert_eq!(text, "caffè");
}

#[test]
fn html_is_reduced_to_its_text() {
    let text = extract_attachment_text("sample.html", "text/html", HTML);
    assert!(text.contains("Weekly pineapple report & notes"), "{text}");
    assert!(!text.contains('<'), "{text}");
    assert!(!text.contains("color"), "{text}");
}

#[test]
fn docx_paragraphs_are_extracted() {
    let text = extract_attachment_text("sample.docx", DOCX_TYPE, DOCX);
    assert_eq!(text, "Quarterly giraffe census\nSecond paragraph\n");
}

#[test]
fn pdf_text_is_extracted() {
    let text = extract_attachment_text("sample.pdf", PDF_TYPE, PDF);
    assert!(text.contains("Annual walnut invoice"), "{text}");
}

#[test]
fn file_extension_selects_the_format_of_a_generic_type() {
    let docx = extract_attachment_text("SAMPLE.DOCX", GENERIC_TYPE, DOCX);
    let pdf = extract_attachment_text("sample.pdf", GENERIC_TYPE, PDF);
    assert!(docx.contains("giraffe"), "{docx}");
    assert!(pdf.contains("walnut"), "{pdf}");
}

#[test]
fn unsupported_types_give_no_text() {
    assert_eq!(extract_attachment_text("a.png", "image/png", TXT), "");
    assert_eq!(extract_attachment_text("a.zip", GENERIC_TYPE, DOCX), "");
    assert_eq!(extract_attachment_text("unnamed", "", TXT), "");
}

#[test]
fn corrupted_docx_gives_no_text() {
    let truncated = &DOCX[..DOCX.len() / 2];
    assert_eq!(extract_attachment_text("a.docx", DOCX_TYPE, truncated), "");
    assert_eq!(extract_attachment_text("a.docx", DOCX_TYPE, TXT), "");
}

#[test]
fn corrupted_pdf_gives_no_text() {
    let truncated = &PDF[..PDF.len() / 2];
    let garbage = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 1 0 R >>\n";
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, truncated), "");
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, garbage), "");
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, TXT), "");
}

#[test]
fn pdf_that_makes_the_library_panic_gives_no_text() {
    let pdf = pdf_document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R >>".to_owned(),
    ]);
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, &pdf), "");
}

#[test]
fn pdf_form_objects_are_followed() {
    let pdf = pdf_with_form("", "BT /F1 12 Tf 72 600 Td (hazelnut) Tj ET");
    let text = extract_attachment_text("a.pdf", PDF_TYPE, &pdf);
    assert!(text.contains("walnut"), "{text}");
    assert!(text.contains("hazelnut"), "{text}");
}

#[test]
fn pdf_form_that_invokes_itself_is_refused() {
    let pdf = pdf_with_form("", "/Fm0 Do");
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, &pdf), "");
}

#[test]
fn pdf_with_a_cyclic_page_tree_is_refused() {
    let pdf = pdf_with_form("/Parent 3 0 R", "");
    assert_eq!(extract_attachment_text("a.pdf", PDF_TYPE, &pdf), "");
}

#[test]
fn extracted_text_is_capped() {
    let long = vec![b'a'; MAX_BODY_TEXT_BYTES + 10];
    let text = extract_attachment_text("long.txt", "text/plain", &long);
    assert_eq!(text.len(), MAX_BODY_TEXT_BYTES);
}

#[test]
fn zip_bomb_stops_at_the_decompression_cap() {
    let chunk = format!("<w:x a=\"{}\"/>", "0".repeat(64 * 1024));
    let bomb = docx_with_padding(1100, &chunk).unwrap();
    assert!(bomb.len() < 1024 * 1024, "{}", bomb.len());
    assert_eq!(extract_attachment_text("a.docx", DOCX_TYPE, &bomb), "");
}

#[test]
fn zip_bomb_of_text_gives_bounded_output() {
    let chunk = format!("<w:t>{}</w:t>", "a".repeat(64 * 1024));
    let bomb = docx_with_padding(300, &chunk).unwrap();
    let text = extract_attachment_text("a.docx", DOCX_TYPE, &bomb);
    assert_eq!(text.len(), MAX_BODY_TEXT_BYTES);
}
