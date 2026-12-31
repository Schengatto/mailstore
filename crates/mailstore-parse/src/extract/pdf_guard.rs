use std::iter::successors;

use pdf_extract::content::{Content, Operation};
use pdf_extract::{Dictionary, Document, Object, ObjectId, Stream};

const MAX_PAGE_LINEAGE: usize = 64;
const MAX_FORM_DEPTH: usize = 16;
const MAX_CONTENT_STREAMS: usize = 100_000;

pub(super) fn has_bounded_recursion(document: &Document) -> bool {
    let mut walk = FormWalk {
        document,
        remaining_streams: MAX_CONTENT_STREAMS,
    };
    document
        .get_pages()
        .into_values()
        .all(|page| walk.page(page))
}

struct FormWalk<'a> {
    document: &'a Document,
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
        let content = document.get_page_content(page_id).unwrap_or_default();
        self.content(&content, resources, 0)
    }

    fn content(&mut self, content: &[u8], resources: Option<&'a Dictionary>, depth: usize) -> bool {
        if depth > MAX_FORM_DEPTH || self.remaining_streams == 0 {
            return false;
        }
        self.remaining_streams -= 1;
        let (Ok(content), Some(resources)) = (Content::decode(content), resources) else {
            return true;
        };
        let document = self.document;
        content
            .operations
            .iter()
            .filter_map(|operation| invoked_form(document, resources, operation))
            .all(|form| self.form(form, resources, depth + 1))
    }

    fn form(&mut self, form: &'a Stream, inherited: &'a Dictionary, depth: usize) -> bool {
        let own = dictionary_entry(self.document, &form.dict, b"Resources");
        let content = form
            .decompressed_content()
            .unwrap_or_else(|_| form.content.clone());
        self.content(&content, own.or(Some(inherited)), depth)
    }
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
