use std::iter::successors;

use pdf_extract::content::{Content, Operation};
use pdf_extract::{Dictionary, Document, Object, ObjectId, Stream};

use super::worker::CancelFlag;

const MAX_PAGE_LINEAGE: usize = 64;
const MAX_FORM_DEPTH: usize = 16;
const MAX_CONTENT_STREAMS: usize = 100_000;
const MAX_STREAM_BYTES: usize = 32 * 1024 * 1024;
const MAX_TOTAL_CONTENT_BYTES: usize = 256 * 1024 * 1024;
const OPERATION_CHARGE_BYTES: usize = 32;

pub(super) fn is_within_limits(document: &Document, cancel: &CancelFlag) -> bool {
    walk_pages(document, MAX_TOTAL_CONTENT_BYTES, cancel)
}

fn walk_pages(document: &Document, byte_budget: usize, cancel: &CancelFlag) -> bool {
    let mut walk = FormWalk {
        document,
        cancel,
        remaining_bytes: byte_budget,
        remaining_streams: MAX_CONTENT_STREAMS,
    };
    document
        .get_pages()
        .into_values()
        .all(|page| walk.page(page))
}

struct FormWalk<'a> {
    document: &'a Document,
    cancel: &'a CancelFlag,
    remaining_bytes: usize,
    remaining_streams: usize,
}

impl<'a> FormWalk<'a> {
    fn page(&mut self, page_id: ObjectId) -> bool {
        let document = self.document;
        let Some(lineage) = lineage_of(document, page_id) else {
            return false;
        };
        let resources = lineage
            .into_iter()
            .find_map(|node| dictionary_entry(document, node, b"Resources"));
        let Some(content) = self.page_content(page_id) else {
            return false;
        };
        self.content(&content, resources, 0)
    }

    fn page_content(&self, page_id: ObjectId) -> Option<Vec<u8>> {
        let mut content = Vec::new();
        for stream_id in self.document.get_page_contents(page_id) {
            if self.cancel.is_cancelled() || content.len() > MAX_STREAM_BYTES {
                return None;
            }
            let part = self.document.get_object(stream_id);
            let Ok(stream) = part.and_then(Object::as_stream) else {
                continue;
            };
            content.extend(decompressed(stream));
            content.push(b'\n');
        }
        Some(content)
    }

    fn content(&mut self, content: &[u8], resources: Option<&'a Dictionary>, depth: usize) -> bool {
        if !self.admit(content.len(), depth) {
            return false;
        }
        let Ok(content) = Content::decode(content) else {
            return true;
        };
        let decoded_bytes = content
            .operations
            .len()
            .saturating_mul(OPERATION_CHARGE_BYTES);
        if !self.charge(decoded_bytes) {
            return false;
        }
        let Some(resources) = resources else {
            return true;
        };
        let document = self.document;
        content
            .operations
            .iter()
            .filter_map(|operation| invoked_form(document, resources, operation))
            .all(|form| self.form(form, resources, depth + 1))
    }

    fn admit(&mut self, length: usize, depth: usize) -> bool {
        let is_allowed = depth <= MAX_FORM_DEPTH
            && length <= MAX_STREAM_BYTES
            && self.remaining_streams > 0
            && !self.cancel.is_cancelled();
        if !is_allowed {
            return false;
        }
        self.remaining_streams -= 1;
        self.charge(length)
    }

    fn charge(&mut self, bytes: usize) -> bool {
        let left = self.remaining_bytes.checked_sub(bytes);
        self.remaining_bytes = left.unwrap_or_default();
        left.is_some()
    }

    fn form(&mut self, form: &'a Stream, inherited: &'a Dictionary, depth: usize) -> bool {
        let own = dictionary_entry(self.document, &form.dict, b"Resources");
        self.content(&decompressed(form), own.or(Some(inherited)), depth)
    }
}

fn decompressed(stream: &Stream) -> Vec<u8> {
    stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone())
}

fn lineage_of(document: &Document, page_id: ObjectId) -> Option<Vec<&Dictionary>> {
    let parent_of = |node: &&Dictionary| {
        let parent_id = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        document.get_dictionary(parent_id).ok()
    };
    let lineage: Vec<_> = successors(document.get_dictionary(page_id).ok(), parent_of)
        .take(MAX_PAGE_LINEAGE + 1)
        .collect();
    (lineage.len() <= MAX_PAGE_LINEAGE).then_some(lineage)
}

fn dictionary_entry<'a>(
    document: &'a Document,
    dictionary: &'a Dictionary,
    key: &[u8],
) -> Option<&'a Dictionary> {
    dictionary.get_deref(key, document).ok()?.as_dict().ok()
}

fn invoked_form<'a>(
    document: &'a Document,
    resources: &'a Dictionary,
    operation: &Operation,
) -> Option<&'a Stream> {
    if operation.operator != "Do" {
        return None;
    }
    let name = operation.operands.first()?.as_name().ok()?;
    let forms = dictionary_entry(document, resources, b"XObject")?;
    forms.get_deref(name, document).ok()?.as_stream().ok()
}

#[cfg(test)]
mod tests {
    use pdf_extract::{Dictionary, Document, Object, ObjectId, Stream};

    use super::{CancelFlag, is_within_limits, walk_pages};

    fn dictionary<const N: usize>(entries: [(&str, Object); N]) -> Dictionary {
        let mut dictionary = Dictionary::new();
        for (key, value) in entries {
            dictionary.set(key, value);
        }
        dictionary
    }

    fn add_stream(document: &mut Document, content: Vec<u8>) -> ObjectId {
        document.add_object(Stream::new(Dictionary::new(), content))
    }

    fn one_page_document(document: &mut Document, contents: Object, resources: Dictionary) {
        let pages_id = document.new_object_id();
        let page = document.add_object(dictionary([
            ("Type", Object::Name(b"Page".to_vec())),
            ("Parent", pages_id.into()),
            ("Contents", contents),
            ("Resources", resources.into()),
        ]));
        let pages = dictionary([
            ("Type", Object::Name(b"Pages".to_vec())),
            ("Kids", vec![page.into()].into()),
        ]);
        document.objects.insert(pages_id, pages.into());
        let catalog = document.add_object(dictionary([("Pages", pages_id.into())]));
        document.trailer.set("Root", catalog);
    }

    fn document_invoking_a_form(times: usize, form_bytes: usize) -> Document {
        let mut document = Document::with_version("1.5");
        let form = add_stream(&mut document, vec![b' '; form_bytes]);
        let contents = add_stream(&mut document, "/Fm0 Do ".repeat(times).into_bytes());
        let forms = dictionary([("Fm0", form.into())]);
        let resources = dictionary([("XObject", forms.into())]);
        one_page_document(&mut document, contents.into(), resources);
        document
    }

    #[test]
    fn every_invocation_of_a_form_is_charged() {
        let document = document_invoking_a_form(1000, 1024);
        let cancel = CancelFlag::default();
        assert!(!walk_pages(&document, 512 * 1024, &cancel));
        assert!(walk_pages(&document, 2 * 1024 * 1024, &cancel));
    }

    #[test]
    fn decoded_operations_are_charged() {
        let document = document_invoking_a_form(1000, 0);
        let cancel = CancelFlag::default();
        assert!(!walk_pages(&document, 16 * 1024, &cancel));
        assert!(walk_pages(&document, 64 * 1024, &cancel));
    }

    #[test]
    fn a_content_stream_listed_many_times_is_refused() {
        let mut document = Document::with_version("1.5");
        let part = add_stream(&mut document, vec![b' '; 1024 * 1024]);
        let contents = vec![Object::from(part); 40].into();
        one_page_document(&mut document, contents, Dictionary::new());
        assert!(!is_within_limits(&document, &CancelFlag::default()));
    }

    #[test]
    fn a_cancelled_walk_stops() {
        let document = document_invoking_a_form(1, 1);
        let cancel = CancelFlag::default();
        assert!(is_within_limits(&document, &cancel));
        cancel.cancel();
        assert!(!is_within_limits(&document, &cancel));
    }
}
