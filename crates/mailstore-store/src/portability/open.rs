use std::fmt::Display;
use std::fs;
use std::io::Read;
use std::path::Path;

use mailstore_vault::{Credential, Subkeys, VaultHeader, VaultMode, derive_subkeys};
use secrecy::{ExposeSecret, SecretString};

use super::corpus::{
    ACCESS_TOKEN, ACCOUNT_PASSWORD, ARCHIVE_PASSWORD, CorpusMessage, MESSAGES, REFRESH_TOKEN,
    TOKEN_EXPIRES_AT, TOKEN_SCOPE, raw_message,
};
use crate::{AccountId, BlobSealing, BlobStore, Catalog, CatalogKey, SearchPage};

pub(super) fn verify_archive(root: &Path) {
    let (header, subkeys) = unlocked_subkeys(root);
    let catalog = Catalog::open(root, CatalogKey::Encrypted(subkeys.db_key()))
        .unwrap_or_else(|error| step_failure(root, "open catalog", error));
    let blobs = BlobStore::new(
        root,
        BlobSealing::Encrypted {
            subkeys: &subkeys,
            archive_id: header.archive_id(),
        },
    );
    for message in &MESSAGES {
        verify_message(root, &catalog, &blobs, message);
    }
    verify_credential(root, &catalog);
    verify_oauth_tokens(root, &catalog);
}

fn step_failure(root: &Path, step: &str, error: impl Display) -> ! {
    panic!("{}: {step} failed: {error}", root.display())
}

fn unlocked_subkeys(root: &Path) -> (VaultHeader, Subkeys) {
    let header_bytes = fs::read(root.join("vault.json"))
        .unwrap_or_else(|error| step_failure(root, "read vault header", error));
    let header = VaultHeader::from_json(&header_bytes)
        .unwrap_or_else(|error| step_failure(root, "parse vault header", error));
    assert_eq!(header.mode(), VaultMode::Encrypted, "{}", root.display());
    let password = SecretString::from(ARCHIVE_PASSWORD);
    let dek = header
        .unlock(Credential::Password(&password))
        .unwrap_or_else(|error| step_failure(root, "unlock vault", error));
    let subkeys = derive_subkeys(&dek, header.archive_id())
        .unwrap_or_else(|error| step_failure(root, "derive subkeys", error));
    (header, subkeys)
}

fn verify_message(
    root: &Path,
    catalog: &Catalog<'_>,
    blobs: &BlobStore<'_>,
    message: &CorpusMessage,
) {
    let page = SearchPage {
        offset: 0,
        limit: 10,
    };
    let results = catalog
        .search()
        .search(message.search_term, page)
        .unwrap_or_else(|error| step_failure(root, "search catalog", error));
    assert_eq!(results.messages.len(), 1, "{}: search hits", root.display());
    let mut reader = blobs
        .open(&results.messages[0])
        .unwrap_or_else(|error| step_failure(root, "open blob", error));
    let mut content = Vec::new();
    reader
        .read_to_end(&mut content)
        .unwrap_or_else(|error| step_failure(root, "read blob", error));
    assert_eq!(
        content,
        raw_message(message),
        "{}: blob content",
        root.display()
    );
}

fn verify_credential(root: &Path, catalog: &Catalog<'_>) {
    let password: String = catalog
        .connection()
        .query_row("SELECT password FROM credentials", [], |row| row.get(0))
        .unwrap_or_else(|error| step_failure(root, "read credential", error));
    assert_eq!(password, ACCOUNT_PASSWORD, "{}: credential", root.display());
}

fn verify_oauth_tokens(root: &Path, catalog: &Catalog<'_>) {
    let account_id: i64 = catalog
        .connection()
        .query_row("SELECT account_id FROM oauth_tokens", [], |row| row.get(0))
        .unwrap_or_else(|error| step_failure(root, "find oauth tokens", error));
    let tokens = catalog
        .oauth_tokens(AccountId(account_id))
        .unwrap_or_else(|error| step_failure(root, "read oauth tokens", error))
        .unwrap_or_else(|| step_failure(root, "read oauth tokens", "no row"));
    let refresh_token = tokens
        .refresh_token
        .as_ref()
        .map(ExposeSecret::expose_secret);
    assert_eq!(
        tokens.access_token.expose_secret(),
        ACCESS_TOKEN,
        "{}: access token",
        root.display()
    );
    assert_eq!(
        refresh_token,
        Some(REFRESH_TOKEN),
        "{}: refresh token",
        root.display()
    );
    assert_eq!(
        tokens.expires_at,
        Some(TOKEN_EXPIRES_AT),
        "{}: token expiry",
        root.display()
    );
    assert_eq!(tokens.scope, TOKEN_SCOPE, "{}: token scope", root.display());
}
