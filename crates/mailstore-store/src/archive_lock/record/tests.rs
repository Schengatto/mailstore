use super::super::wall_clock::MAX_EPOCH_MS;
use super::*;

fn sample_record() -> ParsedRecord {
    ParsedRecord {
        device_id: DeviceId::generate().unwrap(),
        pid: 4242,
        owner_token: OwnerToken::generate().unwrap(),
        acquired_at_ms: 1_795_000_000_000,
        heartbeat_at_ms: 1_795_000_030_000,
    }
}

fn json_with(field: &str, value: &str) -> Vec<u8> {
    let text = String::from_utf8(serialize(&sample_record())).unwrap();
    let mut document: serde_json::Value = serde_json::from_str(&text).unwrap();
    document[field] = serde_json::from_str(value).unwrap();
    serde_json::to_vec(&document).unwrap()
}

#[test]
fn record_round_trips() {
    let record = sample_record();
    assert_eq!(parse(&serialize(&record)), Some(record));
}

#[test]
fn serialized_record_is_pretty_json_with_trailing_newline() {
    let bytes = serialize(&sample_record());
    assert!(bytes.ends_with(b"}\n"));
    assert!(bytes.len() < MAX_LOCK_BYTES);
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .contains("\"format\": \"mailstore-lock\"")
    );
}

#[test]
fn parse_rejects_oversize_input() {
    let mut bytes = serialize(&sample_record());
    bytes.resize(MAX_LOCK_BYTES + 1, b' ');
    assert_eq!(parse(&bytes), None);
}

#[test]
fn parse_rejects_wrong_format_and_version() {
    assert_eq!(parse(&json_with("format", "\"other-lock\"")), None);
    assert_eq!(parse(&json_with("version", "2")), None);
    assert_eq!(parse(&json_with("version", "0")), None);
}

#[test]
fn parse_rejects_unknown_fields() {
    assert_eq!(parse(&json_with("extra", "true")), None);
}

#[test]
fn parse_rejects_unrepresentable_times() {
    let beyond_year_9999 = (MAX_EPOCH_MS + 1).to_string();
    assert_eq!(
        parse(&json_with("heartbeat_at_ms", &beyond_year_9999)),
        None
    );
    assert_eq!(parse(&json_with("acquired_at_ms", &beyond_year_9999)), None);
    assert_eq!(
        parse(&json_with("heartbeat_at_ms", "18446744073709551615")),
        None
    );
}

#[test]
fn parse_rejects_bad_hex() {
    assert_eq!(parse(&json_with("device_id", "\"zz\"")), None);
    assert_eq!(
        parse(&json_with(
            "owner_token",
            &format!("\"{}\"", "g".repeat(32))
        )),
        None
    );
    assert_eq!(
        parse(&json_with(
            "owner_token",
            &format!("\"{}\"", "a".repeat(30))
        )),
        None
    );
}

#[test]
fn parse_rejects_non_json_and_non_utf8() {
    assert_eq!(parse(b"not json"), None);
    assert_eq!(parse(&[0xff, 0xfe, 0xfd]), None);
    assert_eq!(parse(b""), None);
}

#[test]
fn owner_tokens_differ_and_round_trip_through_hex() {
    let first = OwnerToken::generate().unwrap();
    assert_ne!(first, OwnerToken::generate().unwrap());
    assert_eq!(OwnerToken::from_hex(&first.to_hex()), Some(first));
}
