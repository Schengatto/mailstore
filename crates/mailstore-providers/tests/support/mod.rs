#![allow(dead_code)]

use mailstore_providers::{CatalogError, ProviderCatalog};

pub const VALID_ENTRY: &str = r#"[[provider]]
id = "example"
display_name = "Example Mail"
domains = ["example.com", "example.org"]
auth_methods = ["app_password", "password"]
help_url = "https://help.example.com/imap"

[provider.imap]
host = "imap.example.com"
port = 993
security = "tls"
"#;

pub fn catalog_with(original: &str, replacement: &str) -> Result<ProviderCatalog, CatalogError> {
    assert!(
        VALID_ENTRY.contains(original),
        "fixture does not contain {original:?}"
    );
    ProviderCatalog::from_toml(&VALID_ENTRY.replacen(original, replacement, 1))
}

pub fn second_entry(id: &str, domain: &str) -> String {
    format!(
        r#"
[[provider]]
id = "{id}"
display_name = "Second Mail"
domains = ["{domain}"]
auth_methods = ["password"]

[provider.imap]
host = "imap.{domain}"
port = 993
security = "tls"
"#
    )
}
