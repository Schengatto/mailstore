use tempfile::TempDir;

use super::{AccountId, NewAccount};
use crate::catalog::{Catalog, CatalogKey};

mod accounts;

fn new_catalog() -> (TempDir, Catalog<'static>) {
    let root = tempfile::tempdir().expect("temp dir");
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).expect("create catalog");
    (root, catalog)
}

fn sample_account(username: &str) -> NewAccount<'_> {
    NewAccount {
        provider_id: "generic",
        display_name: "Work",
        kind: "imap",
        host: "imap.example.test",
        port: 993,
        use_tls: true,
        username,
    }
}

fn seed_account(catalog: &Catalog<'_>) -> AccountId {
    catalog
        .add_account(&sample_account("user@example.test"))
        .expect("add account")
}
