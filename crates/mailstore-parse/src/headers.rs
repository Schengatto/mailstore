use mail_parser::{AddressList, Message};

pub(crate) fn subject(message: &Message<'_>) -> String {
    message.subject().unwrap_or_default().to_owned()
}

pub(crate) fn from_address(message: &Message<'_>) -> String {
    message
        .from()
        .and_then(|list| list.first())
        .and_then(|mailbox| mailbox.address())
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn to_addresses(message: &Message<'_>) -> Vec<String> {
    flatten_addresses(message.to())
}

pub(crate) fn cc_addresses(message: &Message<'_>) -> Vec<String> {
    flatten_addresses(message.cc())
}

pub(crate) fn message_id(message: &Message<'_>) -> Option<String> {
    message.message_id().map(|id| format!("<{id}>"))
}

pub(crate) fn sent_at(message: &Message<'_>) -> Option<i64> {
    message
        .date()
        .filter(mail_parser::DateTime::is_valid)
        .map(|date| date.to_timestamp())
}

fn flatten_addresses(list: Option<AddressList<'_>>) -> Vec<String> {
    list.map(|addresses| {
        addresses
            .mailboxes()
            .filter_map(|mailbox| mailbox.address())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}
