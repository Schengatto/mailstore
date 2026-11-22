use base64ct::{Base64, Encoding};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serializer};

fn serialize_fixed<S: Serializer, const N: usize>(
    bytes: &[u8; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&Base64::encode_string(bytes))
}

fn deserialize_fixed<'de, D: Deserializer<'de>, const N: usize>(
    deserializer: D,
) -> Result<[u8; N], D::Error> {
    let text = String::deserialize(deserializer)?;
    let decoded = Base64::decode_vec(&text).map_err(D::Error::custom)?;
    <[u8; N]>::try_from(decoded)
        .map_err(|decoded| D::Error::custom(format!("expected {N} bytes, got {}", decoded.len())))
}

macro_rules! fixed_base64_module {
    ($name:ident, $length:literal) => {
        pub(crate) mod $name {
            use serde::{Deserializer, Serializer};

            pub(crate) fn serialize<S: Serializer>(
                bytes: &[u8; $length],
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                super::serialize_fixed(bytes, serializer)
            }

            pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
                deserializer: D,
            ) -> Result<[u8; $length], D::Error> {
                super::deserialize_fixed(deserializer)
            }
        }
    };
}

fixed_base64_module!(base64_16, 16);
fixed_base64_module!(base64_24, 24);
fixed_base64_module!(base64_48, 48);
