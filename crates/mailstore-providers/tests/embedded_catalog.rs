use mailstore_providers::{AuthMethod, OAuthClientKind, ProviderCatalog, TlsMode};

const INITIAL_IDS: [&str; 17] = [
    "gmail",
    "outlook",
    "microsoft365",
    "yahoo",
    "icloud",
    "aol",
    "gmx",
    "web_de",
    "zoho",
    "fastmail",
    "proton_bridge",
    "libero",
    "virgilio",
    "tiscali",
    "tim",
    "aruba",
    "generic",
];

const DOMAIN_OWNERS: [(&str, &str); 17] = [
    ("gmail.com", "gmail"),
    ("googlemail.com", "gmail"),
    ("outlook.it", "outlook"),
    ("hotmail.com", "outlook"),
    ("live.it", "outlook"),
    ("libero.it", "libero"),
    ("yahoo.it", "yahoo"),
    ("icloud.com", "icloud"),
    ("aol.com", "aol"),
    ("gmx.de", "gmx"),
    ("web.de", "web_de"),
    ("zoho.com", "zoho"),
    ("fastmail.com", "fastmail"),
    ("proton.me", "proton_bridge"),
    ("virgilio.it", "virgilio"),
    ("tiscali.it", "tiscali"),
    ("alice.it", "tim"),
];

#[cfg(test)]
fn embedded() -> ProviderCatalog {
    ProviderCatalog::embedded().unwrap()
}

#[test]
fn embedded_catalog_is_valid() {
    assert!(ProviderCatalog::embedded().is_ok());
}

#[test]
fn lists_every_initial_provider() {
    let catalog = embedded();

    let ids: Vec<&str> = catalog.providers().iter().map(|p| p.id.as_str()).collect();

    assert_eq!(ids, INITIAL_IDS);
}

#[test]
fn resolves_definition_of_done_domains() {
    let catalog = embedded();

    for (domain, expected_id) in DOMAIN_OWNERS {
        let provider = catalog.resolve_email(&format!("user@{domain}")).unwrap();
        assert_eq!(provider.id, expected_id, "domain {domain}");
    }
}

#[test]
fn microsoft_accounts_use_only_oauth2() {
    let catalog = embedded();

    for id in ["outlook", "microsoft365"] {
        let provider = catalog.by_id(id).unwrap();
        assert_eq!(provider.auth_methods, [AuthMethod::OAuth2], "provider {id}");
    }
}

#[test]
fn gmail_prefers_oauth2_with_app_password_fallback() {
    let catalog = embedded();

    let gmail = catalog.by_id("gmail").unwrap();

    assert_eq!(
        gmail.auth_methods,
        [AuthMethod::OAuth2, AuthMethod::AppPassword]
    );
}

#[test]
fn generic_entry_has_no_server_and_no_domains() {
    let catalog = embedded();

    let generic = catalog.by_id("generic").unwrap();

    assert!(generic.imap.is_none());
    assert!(generic.domains.is_empty());
}

#[test]
fn every_server_uses_tls_or_starttls_on_a_standard_port() {
    let catalog = embedded();

    for provider in catalog.providers() {
        let Some(imap) = &provider.imap else {
            continue;
        };
        let is_bridge = provider.id == "proton_bridge";
        let expected = if is_bridge {
            (1143, TlsMode::StartTls)
        } else {
            (993, TlsMode::Tls)
        };
        assert_eq!(
            (imap.port.get(), imap.security),
            expected,
            "provider {}",
            provider.id
        );
    }
}

#[test]
fn every_entry_with_a_server_has_a_help_url() {
    let catalog = embedded();

    for provider in catalog.providers().iter().filter(|p| p.imap.is_some()) {
        assert!(provider.help_url.is_some(), "provider {}", provider.id);
    }
}

#[test]
fn oauth_providers_have_endpoints() {
    let catalog = embedded();

    let gmail = catalog.by_id("gmail").unwrap().oauth.as_ref().unwrap();
    assert_eq!(gmail.client, OAuthClientKind::Google);
    assert!(
        gmail
            .scopes
            .contains(&"https://mail.google.com/".to_owned())
    );
    assert_eq!(
        gmail
            .authorization_parameters
            .get("access_type")
            .map(String::as_str),
        Some("offline")
    );
    for id in ["outlook", "microsoft365"] {
        let endpoints = catalog.by_id(id).unwrap().oauth.as_ref().unwrap();
        assert_eq!(
            endpoints.client,
            OAuthClientKind::Microsoft,
            "provider {id}"
        );
        for scope in [
            "https://outlook.office.com/IMAP.AccessAsUser.All",
            "offline_access",
        ] {
            assert!(endpoints.scopes.iter().any(|s| s == scope), "provider {id}");
        }
    }
}

#[test]
fn only_oauth_providers_have_endpoints() {
    let catalog = embedded();

    for provider in catalog.providers() {
        assert_eq!(
            provider.oauth.is_some(),
            provider.auth_methods.contains(&AuthMethod::OAuth2),
            "provider {}",
            provider.id
        );
    }
}
