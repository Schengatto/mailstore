#![cfg(feature = "ipc")]

use std::collections::BTreeSet;

use mailstore_providers::ProviderCatalog;
use serde_json::Value;

const PROVIDER_KEYS: [&str; 6] = [
    "authMethods",
    "displayName",
    "domains",
    "helpUrl",
    "id",
    "imap",
];
const IMAP_KEYS: [&str; 3] = ["host", "port", "security"];

#[cfg(test)]
fn gmail_json() -> Value {
    let catalog = ProviderCatalog::embedded().unwrap();
    serde_json::to_value(catalog.by_id("gmail").unwrap()).unwrap()
}

#[cfg(test)]
fn key_set(value: &Value) -> BTreeSet<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn provider_serializes_with_camel_case_keys_only() {
    let json = gmail_json();

    assert_eq!(key_set(&json), BTreeSet::from(PROVIDER_KEYS));
}

#[test]
fn imap_server_serializes_port_as_number() {
    let json = gmail_json();

    assert_eq!(key_set(&json["imap"]), BTreeSet::from(IMAP_KEYS));
    assert_eq!(json["imap"]["host"], "imap.gmail.com");
    assert_eq!(json["imap"]["port"], 993);
    assert_eq!(json["imap"]["security"], "tls");
}

#[test]
fn auth_methods_serialize_as_catalog_names() {
    let json = gmail_json();

    assert_eq!(
        json["authMethods"],
        serde_json::json!(["oauth2", "app_password"])
    );
    assert_eq!(json["displayName"], "Gmail");
}
