use crate::message_ref::MessageRef;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageText {
    pub subject: String,
    pub from_address: String,
    pub body_text: String,
    pub attachments_text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchPage {
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub messages: Vec<MessageRef>,
    pub has_more: bool,
}
