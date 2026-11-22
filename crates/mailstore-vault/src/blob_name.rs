use hmac::{Hmac, KeyInit, Mac};
use secrecy::ExposeSecret;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::keys::Subkeys;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobName(String);

impl BlobName {
    pub fn keyed(subkeys: &Subkeys, message_sha256: &[u8; 32]) -> BlobName {
        let mut block_key = Zeroizing::new([0u8; 64]);
        block_key[..32].copy_from_slice(subkeys.blob_name_key().expose_secret());
        let mut mac = <Hmac<Sha256> as KeyInit>::new((&*block_key).into());
        mac.update(message_sha256);
        BlobName(base16ct::lower::encode_string(&mac.finalize().into_bytes()))
    }

    pub fn plain(message_sha256: &[u8; 32]) -> BlobName {
        BlobName(base16ct::lower::encode_string(message_sha256))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
