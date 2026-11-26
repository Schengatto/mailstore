#[cfg(test)]
mod support;

use mailstore_providers::ProviderCatalog;
use support::{VALID_ENTRY, catalog_with, second_entry};

#[cfg(test)]
fn two_provider_catalog() -> ProviderCatalog {
    let text = format!("{VALID_ENTRY}{}", second_entry("other", "other.net"));
    ProviderCatalog::from_toml(&text).unwrap()
}

#[test]
fn resolves_email_address() {
    let catalog = two_provider_catalog();

    assert_eq!(catalog.resolve_email("user@other.net").unwrap().id, "other");
}

#[test]
fn resolves_email_case_insensitively() {
    let catalog = two_provider_catalog();

    let provider = catalog.resolve_email("Mario.Rossi@EXAMPLE.Com").unwrap();

    assert_eq!(provider.id, "example");
}

#[test]
fn resolves_bare_domain() {
    let catalog = two_provider_catalog();

    assert_eq!(catalog.resolve_domain("example.org").unwrap().id, "example");
}

#[test]
fn resolves_domain_with_trailing_dot() {
    let catalog = two_provider_catalog();

    assert_eq!(
        catalog.resolve_domain("example.com.").unwrap().id,
        "example"
    );
}

#[test]
fn ignores_surrounding_whitespace() {
    let catalog = two_provider_catalog();

    let provider = catalog.resolve_email("  user@example.org ").unwrap();

    assert_eq!(provider.id, "example");
}

#[test]
fn uses_text_after_last_at_sign() {
    let catalog = two_provider_catalog();

    let provider = catalog.resolve_email("\"a@b\"@example.com").unwrap();

    assert_eq!(provider.id, "example");
}

#[test]
fn returns_none_without_at_sign() {
    let catalog = two_provider_catalog();

    assert!(catalog.resolve_email("example.com").is_none());
}

#[test]
fn returns_none_for_unknown_domain() {
    let catalog = two_provider_catalog();

    assert!(catalog.resolve_domain("unknown.dev").is_none());
}

#[test]
fn does_not_resolve_subdomain() {
    let catalog = two_provider_catalog();

    assert!(catalog.resolve_email("user@mail.example.com").is_none());
}

#[test]
fn does_not_resolve_parent_domain() {
    let catalog = catalog_with(
        "[\"example.com\", \"example.org\"]",
        "[\"mail.example.com\"]",
    )
    .unwrap();

    assert!(catalog.resolve_domain("example.com").is_none());
    assert!(catalog.resolve_domain("mail.example.com").is_some());
}

#[test]
fn finds_provider_by_id() {
    let catalog = two_provider_catalog();

    assert_eq!(catalog.by_id("other").unwrap().display_name, "Second Mail");
}

#[test]
fn returns_none_for_unknown_id() {
    let catalog = two_provider_catalog();

    assert!(catalog.by_id("missing").is_none());
}

#[test]
fn keeps_file_order() {
    let catalog = two_provider_catalog();

    let ids: Vec<&str> = catalog.providers().iter().map(|p| p.id.as_str()).collect();

    assert_eq!(ids, ["example", "other"]);
}
