pub(super) const ARCHIVE_PASSWORD: &str = "velvet lantern drifts over quiet harbor mornings";
pub(super) const ACCOUNT_USERNAME: &str = "archive.reader@example.org";
pub(super) const ACCOUNT_PASSWORD: &str = "copper kettle whistles beside frozen meadow";

pub(super) const ACCESS_TOKEN: &str = "ya29.amber-falcon-glides-over-silent-canyons";
pub(super) const REFRESH_TOKEN: &str = "1//0g-granite-lighthouse-guards-the-northern-cove";
pub(super) const TOKEN_EXPIRES_AT: i64 = 1_795_690_800;
pub(super) const TOKEN_SCOPE: &str = "https://mail.google.com/";

const MESSAGE_DATE: &str = "Thu, 26 Nov 2026 10:00:00 +0000";

pub(super) struct CorpusMessage {
    pub(super) subject: &'static str,
    pub(super) from_address: &'static str,
    pub(super) to_address: &'static str,
    pub(super) body: &'static str,
    pub(super) search_term: &'static str,
}

pub(super) const MESSAGES: [CorpusMessage; 3] = [
    CorpusMessage {
        subject: "Encyclopedia delivery schedule",
        from_address: "anna.miller@example.org",
        to_address: "peter.brown@example.org",
        body: "The crates of books arrive on Monday morning before the library opens.",
        search_term: "encyclopedia",
    },
    CorpusMessage {
        subject: "Thunderstorm lunch at the café",
        from_address: "laura.green@example.org",
        to_address: "david.white@example.org",
        body: "We will share a pot of tea while the rain keeps falling outside.",
        search_term: "thunderstorm",
    },
    CorpusMessage {
        subject: "Refrigerator warranty paperwork",
        from_address: "emma.stone@example.org",
        to_address: "oliver.hall@example.org",
        body: "Please send the signed receipt so the repair visit can be booked.",
        search_term: "refrigerator",
    },
];

pub(super) fn message_id(message: &CorpusMessage) -> String {
    let message_number = MESSAGES
        .iter()
        .position(|candidate| candidate.subject == message.subject)
        .unwrap_or_default();
    format!("portability-{message_number}@example.org")
}

pub(super) fn raw_message(message: &CorpusMessage) -> Vec<u8> {
    [
        format!("From: {}", message.from_address),
        format!("To: {}", message.to_address),
        format!("Subject: {}", message.subject),
        format!("Message-ID: <{}>", message_id(message)),
        format!("Date: {MESSAGE_DATE}"),
        String::new(),
        message.body.to_owned(),
    ]
    .join("\r\n")
    .into_bytes()
}

pub(super) fn needles() -> Vec<&'static str> {
    let message_texts = MESSAGES.iter().flat_map(|message| {
        [
            message.subject,
            message.body,
            message.from_address,
            message.to_address,
        ]
    });
    message_texts
        .chain([
            ACCOUNT_USERNAME,
            ACCOUNT_PASSWORD,
            ARCHIVE_PASSWORD,
            ACCESS_TOKEN,
            REFRESH_TOKEN,
        ])
        .collect()
}

#[test]
fn raw_message_carries_subject_addresses_and_body() {
    for message in &MESSAGES {
        let raw = String::from_utf8(raw_message(message)).unwrap();
        let (headers, body) = raw.split_once("\r\n\r\n").unwrap();

        assert!(headers.contains(&format!("From: {}", message.from_address)));
        assert!(headers.contains(&format!("To: {}", message.to_address)));
        assert!(headers.contains(&format!("Subject: {}", message.subject)));
        assert!(headers.contains(&format!("Date: {MESSAGE_DATE}")));
        assert_eq!(body, message.body);
    }
}

#[test]
fn needles_are_distinct_and_long_enough() {
    let needles = needles();

    for (index, needle) in needles.iter().enumerate() {
        assert!(needle.len() >= 12, "needle too short: {needle}");
        for (other_index, other) in needles.iter().enumerate() {
            assert!(
                index == other_index || !other.contains(needle),
                "needle {needle:?} is contained in {other:?}"
            );
        }
    }
}

#[test]
fn each_search_term_matches_exactly_one_subject() {
    for message in &MESSAGES {
        let matching_subjects = MESSAGES
            .iter()
            .filter(|candidate| {
                candidate
                    .subject
                    .to_lowercase()
                    .contains(message.search_term)
            })
            .count();

        assert_eq!(matching_subjects, 1, "search term {}", message.search_term);
    }
}
