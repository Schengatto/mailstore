use secrecy::{ExposeSecret, SecretString};
use url::form_urlencoded::Serializer;

use crate::oauth::authorization::AuthorizationCode;
use crate::oauth::client_ids::OAuthClient;
use crate::oauth::pkce::PkceVerifier;

pub(super) fn exchange(
    client: &OAuthClient,
    code: &AuthorizationCode,
    redirect_uri: &str,
    verifier: &PkceVerifier,
) -> String {
    let mut form = Serializer::new(String::new());
    form.append_pair("grant_type", "authorization_code")
        .append_pair("code", code.expose())
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_verifier", verifier.expose());
    append_client_credentials(&mut form, client);
    form.finish()
}

pub(super) fn refresh(client: &OAuthClient, refresh_token: &SecretString) -> String {
    let mut form = Serializer::new(String::new());
    form.append_pair("grant_type", "refresh_token")
        .append_pair("refresh_token", refresh_token.expose_secret());
    append_client_credentials(&mut form, client);
    form.finish()
}

fn append_client_credentials(form: &mut Serializer<'_, String>, client: &OAuthClient) {
    form.append_pair("client_id", client.client_id());
    if let Some(secret) = client.client_secret() {
        form.append_pair("client_secret", secret.expose_secret());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClientRegistry;
    use crate::catalog::ProviderCatalog;

    const MICROSOFT_ID: &str = "microsoft-test-id";
    const GOOGLE_ID: &str = "google-test-id";
    const GOOGLE_SECRET: &str = "google-test-secret";

    fn client_of(provider_id: &str) -> OAuthClient {
        let catalog = ProviderCatalog::embedded().unwrap();
        let provider = catalog.by_id(provider_id).unwrap();
        ClientRegistry::new(Some(MICROSOFT_ID), Some(GOOGLE_ID), Some(GOOGLE_SECRET))
            .client_for(provider)
            .unwrap()
    }

    fn fields(form: &str) -> Vec<(String, String)> {
        url::form_urlencoded::parse(form.as_bytes())
            .into_owned()
            .collect()
    }

    fn value<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
        fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    fn exchange_fields(provider_id: &str, verifier: &PkceVerifier) -> Vec<(String, String)> {
        let code = AuthorizationCode(SecretString::from("code-value"));
        let redirect = "http://127.0.0.1:4000/callback";
        fields(&exchange(
            &client_of(provider_id),
            &code,
            redirect,
            verifier,
        ))
    }

    #[test]
    fn exchange_form_carries_verifier_redirect_uri_and_client_id() {
        let verifier = PkceVerifier::generate().unwrap();

        let fields = exchange_fields("outlook", &verifier);

        assert_eq!(value(&fields, "grant_type"), Some("authorization_code"));
        assert_eq!(value(&fields, "code"), Some("code-value"));
        assert_eq!(value(&fields, "code_verifier"), Some(verifier.expose()));
        assert_eq!(
            value(&fields, "redirect_uri"),
            Some("http://127.0.0.1:4000/callback")
        );
        assert_eq!(value(&fields, "client_id"), Some(MICROSOFT_ID));
    }

    #[test]
    fn exchange_form_carries_secret_only_for_google() {
        let verifier = PkceVerifier::generate().unwrap();

        let microsoft = exchange_fields("outlook", &verifier);
        let google = exchange_fields("gmail", &verifier);

        assert_eq!(value(&microsoft, "client_secret"), None);
        assert_eq!(value(&google, "client_secret"), Some(GOOGLE_SECRET));
        assert_eq!(value(&google, "client_id"), Some(GOOGLE_ID));
    }

    #[test]
    fn refresh_form_carries_token_and_no_scope() {
        let token = SecretString::from("refresh-value");

        let fields = fields(&refresh(&client_of("gmail"), &token));

        assert_eq!(value(&fields, "grant_type"), Some("refresh_token"));
        assert_eq!(value(&fields, "refresh_token"), Some("refresh-value"));
        assert_eq!(value(&fields, "client_secret"), Some(GOOGLE_SECRET));
        assert_eq!(value(&fields, "scope"), None);
    }
}
