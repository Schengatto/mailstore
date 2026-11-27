use std::io::{self, Read};

use crate::catalog::writes::MessageMetadata;
use crate::error::StoreError;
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

pub trait TextExtractor {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText>;
}

pub trait MessageAnalyzer {
    fn analyze(&self, raw: &[u8]) -> (MessageMetadata, MessageText);
}

#[derive(Debug)]
pub struct RebuildFailure {
    pub message: MessageRef,
    pub error: StoreError,
}

#[derive(Debug, Default)]
pub struct RebuildReport {
    pub indexed: usize,
    pub fallbacks: usize,
    pub failures: Vec<RebuildFailure>,
}
