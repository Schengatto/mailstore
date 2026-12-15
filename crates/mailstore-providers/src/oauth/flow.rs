use std::io;
use std::sync::Arc;

use super::authorization::AuthorizationUrl;
use super::callback::validate_callback;
use super::client_ids::OAuthClient;
use super::error::OAuthError;
use super::pkce::{AuthorizationState, PkceVerifier};
use super::redirect::AuthorizationRedirect;
use super::token_client::{CodeGrant, TokenClient, TokenSet};

pub async fn authorize<R: AuthorizationRedirect>(
    client: &OAuthClient,
    token_client: &TokenClient,
    redirect: R,
    open_browser: impl FnOnce(&AuthorizationUrl) -> io::Result<()>,
) -> Result<TokenSet, OAuthError> {
    let verifier = PkceVerifier::generate()?;
    let state = Arc::new(AuthorizationState::generate()?);
    let redirect_uri = redirect.redirect_uri().to_owned();
    let url = AuthorizationUrl::build(client, &redirect_uri, &state, &verifier)?;
    open_browser(&url).map_err(OAuthError::BrowserLaunchFailed)?;
    let parameters = redirect.wait_for_callback(Arc::clone(&state)).await?;
    let code = validate_callback(parameters, &state)?;
    let grant = CodeGrant {
        code,
        redirect_uri: &redirect_uri,
        verifier: &verifier,
    };
    token_client.exchange_code(client, grant).await
}
