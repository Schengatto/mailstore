use mailstore_providers::{ClientRegistry, OAuthClientKind, OAuthError, Provider, ProviderCatalog};

const MICROSOFT_ID: &str = "sample-microsoft-id";
const GOOGLE_ID: &str = "sample-google-id";
const GOOGLE_SECRET: &str = "sample-google-secret";

#[cfg(test)]
fn embedded_provider(id: &str) -> Provider {
    ProviderCatalog::embedded()
        .unwrap()
        .by_id(id)
        .unwrap()
        .clone()
}

#[test]
fn microsoft_without_client_id_is_not_configured() {
    let registry = ClientRegistry::new(None, Some(GOOGLE_ID), Some(GOOGLE_SECRET));

    let result = registry.client_for(&embedded_provider("outlook"));

    assert!(matches!(
        result,
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Microsoft))
    ));
}

#[test]
fn google_without_client_id_is_not_configured() {
    let registry = ClientRegistry::new(Some(MICROSOFT_ID), None, Some(GOOGLE_SECRET));

    let result = registry.client_for(&embedded_provider("gmail"));

    assert!(matches!(
        result,
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Google))
    ));
}

#[test]
fn google_without_secret_is_not_configured() {
    let registry = ClientRegistry::new(Some(MICROSOFT_ID), Some(GOOGLE_ID), None);

    let result = registry.client_for(&embedded_provider("gmail"));

    assert!(matches!(
        result,
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Google))
    ));
}

#[test]
fn empty_client_id_counts_as_missing() {
    let registry = ClientRegistry::new(Some(""), Some(""), Some(""));

    assert!(matches!(
        registry.client_for(&embedded_provider("outlook")),
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Microsoft))
    ));
    assert!(matches!(
        registry.client_for(&embedded_provider("gmail")),
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Google))
    ));
}

#[test]
fn provider_without_oauth_is_not_offered() {
    let registry = ClientRegistry::new(Some(MICROSOFT_ID), Some(GOOGLE_ID), Some(GOOGLE_SECRET));

    let result = registry.client_for(&embedded_provider("yahoo"));

    assert!(matches!(result, Err(OAuthError::OAuthNotOffered)));
}

#[test]
fn configured_provider_yields_client() {
    let registry = ClientRegistry::new(Some(MICROSOFT_ID), Some(GOOGLE_ID), Some(GOOGLE_SECRET));

    let microsoft = registry.client_for(&embedded_provider("outlook")).unwrap();
    let google = registry.client_for(&embedded_provider("gmail")).unwrap();

    assert_eq!(microsoft.kind(), OAuthClientKind::Microsoft);
    assert_eq!(
        microsoft.endpoints(),
        embedded_provider("outlook").oauth.as_ref().unwrap()
    );
    assert_eq!(google.kind(), OAuthClientKind::Google);
    assert_eq!(google.endpoints().client, OAuthClientKind::Google);
}

#[test]
fn client_debug_shows_kind_only() {
    let registry = ClientRegistry::new(Some(MICROSOFT_ID), Some(GOOGLE_ID), Some(GOOGLE_SECRET));
    let client = registry.client_for(&embedded_provider("gmail")).unwrap();

    let client_text = format!("{client:?}");
    let registry_text = format!("{registry:?}");

    assert!(client_text.contains("Google"));
    for text in [&client_text, &registry_text] {
        for needle in [MICROSOFT_ID, GOOGLE_ID, GOOGLE_SECRET] {
            assert!(!text.contains(needle));
        }
    }
}

#[test]
fn build_without_environment_reports_not_configured() {
    if option_env!("MAILSTORE_OAUTH_MICROSOFT_CLIENT_ID").is_some()
        || option_env!("MAILSTORE_OAUTH_GOOGLE_CLIENT_ID").is_some()
        || option_env!("MAILSTORE_OAUTH_GOOGLE_CLIENT_SECRET").is_some()
    {
        return;
    }
    let registry = ClientRegistry::from_build_environment();

    assert!(matches!(
        registry.client_for(&embedded_provider("outlook")),
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Microsoft))
    ));
    assert!(matches!(
        registry.client_for(&embedded_provider("gmail")),
        Err(OAuthError::ClientNotConfigured(OAuthClientKind::Google))
    ));
}
