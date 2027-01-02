use secrecy::SecretString;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

use crate::error::LegacyError;

use super::LegacyCredential;

const SUPPORTED_VERSION: u64 = 1;

#[derive(Deserialize)]
struct Header {
    version: u64,
}

#[derive(Deserialize)]
struct Payload {
    credentials: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    account_id: i64,
    username: String,
    #[serde(deserialize_with = "secret")]
    password: SecretString,
}

pub(super) fn parse_credentials(bytes: &[u8]) -> Result<Vec<LegacyCredential>, LegacyError> {
    let header: Header = decode(bytes)?;
    if header.version != SUPPORTED_VERSION {
        return Err(LegacyError::UnsupportedCredentialsVersion);
    }
    let payload: Payload = decode(bytes)?;
    Ok(payload.credentials.into_iter().map(credential).collect())
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, LegacyError> {
    serde_json::from_slice(bytes).map_err(|_| LegacyError::CredentialsMalformed)
}

fn secret<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SecretString, D::Error> {
    String::deserialize(deserializer).map(SecretString::from)
}

fn credential(entry: Entry) -> LegacyCredential {
    LegacyCredential {
        account_id: entry.account_id,
        username: entry.username,
        password: entry.password,
    }
}
