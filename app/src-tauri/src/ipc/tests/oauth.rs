use serde_json::json;

use super::harness::{error_of, unlocked_harness};

#[test]
fn authorize_oauth_for_a_new_account_with_an_unknown_provider_is_rejected() {
    let harness = unlocked_harness();

    let outcome = harness.call(
        "accounts_authorize_oauth",
        json!({ "request": {
            "kind": "new",
            "providerId": "no-such-provider",
            "displayName": "Work",
            "username": "me@example.test",
        } }),
    );

    assert_eq!(outcome, Err(error_of("UnknownProvider")));
}

#[test]
fn authorize_oauth_for_a_missing_existing_account_is_rejected() {
    let harness = unlocked_harness();

    let outcome = harness.call(
        "accounts_authorize_oauth",
        json!({ "request": { "kind": "existing", "accountId": 999 } }),
    );

    assert_eq!(outcome, Err(error_of("AccountNotFound")));
}
