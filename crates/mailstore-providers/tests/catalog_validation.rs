#[cfg(test)]
mod support;

use mailstore_providers::{AuthMethod, CatalogError, EntryProblem, ProviderCatalog};
use support::{VALID_ENTRY, catalog_with, second_entry};

const WITHOUT_SERVER: &str = r#"[[provider]]
id = "manual"
display_name = "Manual Setup"
auth_methods = ["password"]
"#;

const IMAP_BLOCK: &str =
    "[provider.imap]\nhost = \"imap.example.com\"\nport = 993\nsecurity = \"tls\"\n";

#[test]
fn accepts_valid_entry() {
    assert!(ProviderCatalog::from_toml(VALID_ENTRY).is_ok());
}

#[test]
fn accepts_entry_without_server_or_domains() {
    let catalog = ProviderCatalog::from_toml(WITHOUT_SERVER).unwrap();

    assert!(catalog.providers()[0].imap.is_none());
    assert!(catalog.providers()[0].domains.is_empty());
}

#[test]
fn rejects_uppercase_id() {
    let result = catalog_with("id = \"example\"", "id = \"Example\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidId,
            ..
        })
    ));
}

#[test]
fn rejects_id_starting_with_digit() {
    let result = catalog_with("id = \"example\"", "id = \"1example\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidId,
            ..
        })
    ));
}

#[test]
fn rejects_id_with_hyphen() {
    let result = catalog_with("id = \"example\"", "id = \"ex-ample\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidId,
            ..
        })
    ));
}

#[test]
fn rejects_empty_id() {
    let result = catalog_with("id = \"example\"", "id = \"\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidId,
            ..
        })
    ));
}

#[test]
fn rejects_blank_display_name() {
    let result = catalog_with("\"Example Mail\"", "\"  \"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::BlankDisplayName,
            ..
        })
    ));
}

fn assert_invalid_domain(replacement: &str) {
    let result = catalog_with("\"example.com\"", replacement);

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidDomain(_),
            ..
        })
    ));
}

#[test]
fn rejects_uppercase_domain() {
    assert_invalid_domain("\"Example.com\"");
}

#[test]
fn rejects_single_label_domain() {
    assert_invalid_domain("\"localhost\"");
}

#[test]
fn rejects_domain_with_empty_label() {
    assert_invalid_domain("\"example..com\"");
}

#[test]
fn rejects_domain_with_leading_hyphen() {
    assert_invalid_domain("\"-example.com\"");
}

#[test]
fn rejects_domain_with_trailing_dot() {
    assert_invalid_domain("\"example.com.\"");
}

#[test]
fn rejects_invalid_imap_host() {
    let result = catalog_with("\"imap.example.com\"", "\"imap example.com\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidHost(_),
            ..
        })
    ));
}

#[test]
fn rejects_uppercase_imap_host() {
    let result = catalog_with("\"imap.example.com\"", "\"IMAP.example.com\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InvalidHost(_),
            ..
        })
    ));
}

#[test]
fn accepts_ipv4_loopback_host() {
    let result = catalog_with("\"imap.example.com\"", "\"127.0.0.1\"");

    assert!(result.is_ok());
}

#[test]
fn rejects_domains_without_server() {
    let result = catalog_with(IMAP_BLOCK, "");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::DomainsWithoutServer,
            ..
        })
    ));
}

#[test]
fn rejects_empty_auth_methods() {
    let result = catalog_with("[\"app_password\", \"password\"]", "[]");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::NoAuthMethods,
            ..
        })
    ));
}

#[test]
fn rejects_repeated_auth_method() {
    let result = catalog_with(
        "\"app_password\", \"password\"",
        "\"password\", \"password\"",
    );

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::RepeatedAuthMethod(AuthMethod::Password),
            ..
        })
    ));
}

#[test]
fn rejects_http_help_url() {
    let result = catalog_with("https://help", "http://help");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InsecureHelpUrl(_),
            ..
        })
    ));
}

#[test]
fn rejects_malformed_help_url() {
    let result = catalog_with("\"https://help.example.com/imap\"", "\"not a url\"");

    assert!(matches!(
        result,
        Err(CatalogError::InvalidEntry {
            problem: EntryProblem::InsecureHelpUrl(_),
            ..
        })
    ));
}

#[test]
fn accepts_missing_help_url() {
    let result = catalog_with("help_url = \"https://help.example.com/imap\"\n", "");

    assert!(result.is_ok());
}

#[test]
fn rejects_duplicate_id() {
    let text = format!("{VALID_ENTRY}{}", second_entry("example", "other.com"));

    let result = ProviderCatalog::from_toml(&text);

    assert!(matches!(result, Err(CatalogError::DuplicateId(id)) if id == "example"));
}

#[test]
fn rejects_domain_shared_by_two_providers() {
    let text = format!("{VALID_ENTRY}{}", second_entry("other", "example.com"));

    let result = ProviderCatalog::from_toml(&text);

    assert!(
        matches!(result, Err(CatalogError::DuplicateDomain(domain)) if domain == "example.com")
    );
}

#[test]
fn rejects_domain_repeated_in_one_entry() {
    let result = catalog_with("\"example.org\"", "\"example.com\"");

    assert!(
        matches!(result, Err(CatalogError::DuplicateDomain(domain)) if domain == "example.com")
    );
}

#[test]
fn error_names_the_failing_entry() {
    let message = catalog_with("\"Example Mail\"", "\" \"")
        .unwrap_err()
        .to_string();

    assert!(message.contains("example"));
    assert!(message.contains("display name is blank"));
}
