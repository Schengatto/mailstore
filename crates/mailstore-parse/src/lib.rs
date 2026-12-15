mod charset;
mod limits;

pub use charset::decode_text;
pub use limits::{MAX_BODY_TEXT_BYTES, MAX_INLINED_BYTES};
