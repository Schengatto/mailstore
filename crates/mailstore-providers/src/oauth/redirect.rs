use std::future::Future;
use std::sync::Arc;

use super::callback::CallbackParameters;
use super::error::OAuthError;
use super::pkce::AuthorizationState;

pub trait AuthorizationRedirect {
    fn redirect_uri(&self) -> &str;

    fn wait_for_callback(
        self,
        expected_state: Arc<AuthorizationState>,
    ) -> impl Future<Output = Result<CallbackParameters, OAuthError>> + Send;
}
