#[cfg(test)]
mod support;

use std::num::NonZeroU16;

use mailstore_providers::{AuthMethod, CatalogError, ProviderCatalog, TlsMode};
use support::{VALID_ENTRY, catalog_with};

#[test]
fn parses_valid_entry() {
    let catalog = ProviderCatalog::from_toml(VALID_ENTRY).unwrap();

    let provider = &catalog.providers()[0];
    let imap = provider.imap.as_ref().unwrap();
    assert_eq!(catalog.providers().len(), 1);
    assert_eq!(provider.id, "example");
    assert_eq!(provider.display_name, "Example Mail");
    assert_eq!(provider.domains, ["example.com", "example.org"]);
    assert_eq!(
        provider.auth_methods,
        [AuthMethod::AppPassword, AuthMethod::Password]
    );
    assert_eq!(
        provider.help_url.as_deref(),
        Some("https://help.example.com/imap")
    );
    assert_eq!(imap.host, "imap.example.com");
    assert_eq!(imap.port, NonZeroU16::new(993).unwrap());
    assert_eq!(imap.security, TlsMode::Tls);
}

#[test]
fn rejects_unknown_field() {
    let result = catalog_with(
        "auth_methods = [\"app_password\", \"password\"]",
        "auth_methods = [\"app_password\", \"password\"]\nauth_method = [\"password\"]",
    );

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_unknown_imap_field() {
    let result = catalog_with("port = 993", "port = 993\nunknown_option = true");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_missing_display_name() {
    let result = catalog_with("display_name = \"Example Mail\"\n", "");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_empty_catalog() {
    let result = ProviderCatalog::from_toml("");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_empty_provider_array() {
    let result = ProviderCatalog::from_toml("provider = []");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_port_zero() {
    let result = catalog_with("port = 993", "port = 0");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_port_above_65535() {
    let result = catalog_with("port = 993", "port = 70000");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_unknown_tls_mode() {
    let result = catalog_with("security = \"tls\"", "security = \"ssl\"");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_plaintext_mode() {
    let result = catalog_with("security = \"tls\"", "security = \"none\"");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_unknown_auth_method() {
    let result = catalog_with(
        "auth_methods = [\"app_password\", \"password\"]",
        "auth_methods = [\"kerberos\"]",
    );

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn parses_starttls() {
    let catalog = catalog_with("security = \"tls\"", "security = \"starttls\"").unwrap();

    let imap = catalog.providers()[0].imap.as_ref().unwrap();
    assert_eq!(imap.security, TlsMode::StartTls);
}
