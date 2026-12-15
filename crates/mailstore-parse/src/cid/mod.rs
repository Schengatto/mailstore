mod data_uri;
mod reference;

use std::collections::HashMap;

use mail_parser::{Message, PartId};

use data_uri::ImageStore;
use reference::next_reference;

pub(crate) fn inline_images(
    html: &str,
    message: &Message<'_>,
    part_by_content_id: HashMap<String, PartId>,
) -> String {
    let mut store = ImageStore::new(message, part_by_content_id);
    let mut output = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(found) = next_reference(rest) {
        output.push_str(found.before);
        if !store.write_data_uri(&found.content_id, &mut output) {
            output.push_str(found.original);
        }
        rest = found.rest;
    }
    output.push_str(rest);
    output
}
