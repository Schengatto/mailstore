use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mailstore_providers::TokenSet;
use mailstore_store::OAuthTokenRecord;
use secrecy::{ExposeSecret, SecretString};

pub const REFRESH_MARGIN: Duration = Duration::from_secs(300);

pub(super) fn is_fresh(expires_at: Option<i64>, now: SystemTime) -> bool {
    let margin = i64::try_from(REFRESH_MARGIN.as_secs()).unwrap_or(i64::MAX);
    expires_at.is_some_and(|expiry| expiry.saturating_sub(unix_seconds(now)) >= margin)
}

pub(super) fn expires_at(now: SystemTime, expires_in: Option<Duration>) -> Option<i64> {
    let lifetime = expires_in?;
    let seconds = i64::try_from(lifetime.as_secs()).unwrap_or(i64::MAX);
    Some(unix_seconds(now).saturating_add(seconds))
}

pub(super) fn record_from(
    tokens: &TokenSet,
    now: SystemTime,
    previous: Option<&OAuthTokenRecord>,
) -> OAuthTokenRecord {
    let refresh_token = tokens
        .refresh_token
        .as_ref()
        .or_else(|| previous.and_then(|record| record.refresh_token.as_ref()))
        .map(copy_secret);
    let scope = tokens
        .scope
        .clone()
        .or_else(|| previous.map(|record| record.scope.clone()))
        .unwrap_or_default();
    OAuthTokenRecord::new(
        copy_secret(&tokens.access_token),
        refresh_token,
        expires_at(now, tokens.expires_in),
        scope,
    )
}

pub(super) fn copy_secret(secret: &SecretString) -> SecretString {
    SecretString::from(secret.expose_secret().to_owned())
}

fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    })
}
