use mailstore_providers::is_valid_host_name;

#[test]
fn accepts_plain_host_names() {
    for host in [
        "imap.gmail.com",
        "localhost",
        "a-b.example.org",
        "mx1.mail.it",
    ] {
        assert!(is_valid_host_name(host), "{host}");
    }
}

#[test]
fn accepts_punycode_labels() {
    assert!(is_valid_host_name("xn--bcher-kva.example"));
}

#[test]
fn accepts_dotted_quad_addresses() {
    assert!(is_valid_host_name("192.168.0.1"));
}

#[test]
fn rejects_empty_text() {
    assert!(!is_valid_host_name(""));
}

#[test]
fn rejects_trailing_dot_and_empty_labels() {
    for host in ["imap.example.com.", ".example.com", "a..b"] {
        assert!(!is_valid_host_name(host), "{host}");
    }
}

#[test]
fn rejects_hyphen_at_label_edges() {
    for host in ["-a.example.com", "a-.example.com"] {
        assert!(!is_valid_host_name(host), "{host}");
    }
}

#[test]
fn rejects_uppercase_and_unexpected_characters() {
    for host in [
        "IMAP.example.com",
        "im ap.example.com",
        "imap_x.example.com",
        "bücher.example",
    ] {
        assert!(!is_valid_host_name(host), "{host}");
    }
}

#[test]
fn rejects_bracketed_ipv6_literals() {
    for host in ["[::1]", "::1"] {
        assert!(!is_valid_host_name(host), "{host}");
    }
}

#[test]
fn enforces_label_length_limit() {
    let longest_label = "a".repeat(63);
    let overlong_label = "a".repeat(64);
    assert!(is_valid_host_name(&format!("{longest_label}.com")));
    assert!(!is_valid_host_name(&format!("{overlong_label}.com")));
}

#[test]
fn enforces_total_length_limit() {
    let label = "a".repeat(63);
    let at_limit = format!("{label}.{label}.{label}.{}", "a".repeat(61));
    assert_eq!(at_limit.len(), 253);
    assert!(is_valid_host_name(&at_limit));
    assert!(!is_valid_host_name(&format!("{at_limit}a")));
}
