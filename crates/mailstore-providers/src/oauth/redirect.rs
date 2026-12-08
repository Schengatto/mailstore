use std::future::Future;

use super::authorization::CallbackParameters;
use super::error::OAuthError;

pub trait AuthorizationRedirect {
    fn redirect_uri(&self) -> &str;

    fn wait_for_callback(
        self,
    ) -> impl Future<Output = Result<CallbackParameters, OAuthError>> + Send;
}
