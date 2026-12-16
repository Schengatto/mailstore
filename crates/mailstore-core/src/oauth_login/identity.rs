use mailstore_imap::{
    ConnectionSettings, Credentials, ImapError, ReadOnlySession, Timeouts, TlsTrust,
};
use secrecy::SecretString;

use super::validate::SignInPlan;
use crate::error::CoreError;
use crate::imap_failure::ImapFailure;

pub(super) async fn verify_identity(
    plan: &SignInPlan,
    access_token: &SecretString,
    trust: &TlsTrust,
) -> Result<(), CoreError> {
    let settings = ConnectionSettings {
        endpoint: plan.endpoint.clone(),
        trust: trust.clone(),
        timeouts: Timeouts::default(),
    };
    let credentials = Credentials::OAuth2Bearer {
        username: plan.username.clone(),
        access_token: access_token.clone(),
    };
    let session = ReadOnlySession::open(&settings, &credentials)
        .await
        .map_err(sign_in_error)?;
    session.logout().await.map_err(|error| imap_error(&error))
}

fn sign_in_error(error: ImapError) -> CoreError {
    match error {
        ImapError::AuthenticationFailed(_) => CoreError::OAuthIdentityRejected,
        other => imap_error(&other),
    }
}

fn imap_error(error: &ImapError) -> CoreError {
    CoreError::Imap(ImapFailure::from(error))
}
