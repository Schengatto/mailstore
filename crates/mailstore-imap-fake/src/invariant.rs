use crate::recorder::RecordedCommand;

const READ_ONLY_VERBS: [&str; 10] = [
    "AUTHENTICATE",
    "CAPABILITY",
    "EXAMINE",
    "LIST",
    "LOGIN",
    "LOGOUT",
    "STARTTLS",
    "STATUS",
    "UID FETCH",
    "UID SEARCH",
];

const FORBIDDEN_FETCH_ITEMS: [&str; 2] = ["BODY[", "BINARY["];
const ALLOWED_RFC822_SUFFIXES: [&str; 2] = [".SIZE", ".HEADER"];

pub fn read_only_violations(commands: &[RecordedCommand]) -> Vec<String> {
    commands
        .iter()
        .flat_map(|command| {
            [
                verb_violation(command),
                fetch_violation(command),
                plaintext_credentials_violation(command),
            ]
        })
        .flatten()
        .collect()
}

fn verb_violation(command: &RecordedCommand) -> Option<String> {
    if READ_ONLY_VERBS.contains(&command.verb.as_str()) {
        return None;
    }
    Some(format!("{} is not an allowed read-only verb", command.verb))
}

fn fetch_violation(command: &RecordedCommand) -> Option<String> {
    if command.verb != "UID FETCH" || !fetches_without_peek(&command.arguments) {
        return None;
    }
    Some(format!(
        "{} requests a body without BODY.PEEK: {}",
        command.verb, command.arguments
    ))
}

fn fetches_without_peek(arguments: &str) -> bool {
    let upper = arguments.to_uppercase();
    FORBIDDEN_FETCH_ITEMS
        .iter()
        .any(|item| upper.contains(item))
        || upper.match_indices("RFC822").any(|(position, token)| {
            let rest = &upper[position + token.len()..];
            !ALLOWED_RFC822_SUFFIXES
                .iter()
                .any(|suffix| rest.starts_with(suffix))
        })
}

fn plaintext_credentials_violation(command: &RecordedCommand) -> Option<String> {
    let carries_credentials = matches!(command.verb.as_str(), "LOGIN" | "AUTHENTICATE");
    if !carries_credentials || command.encrypted {
        return None;
    }
    Some(format!(
        "{} was sent before TLS was established",
        command.verb
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(verb: &str, arguments: &str, encrypted: bool) -> RecordedCommand {
        RecordedCommand {
            verb: verb.to_owned(),
            arguments: arguments.to_owned(),
            encrypted,
        }
    }

    #[test]
    fn accepts_read_only_walk() {
        let walk = [
            command("STARTTLS", "", false),
            command("LOGIN", "user secret", true),
            command("LIST", "\"\" \"*\"", true),
            command("STATUS", "INBOX (UIDVALIDITY)", true),
            command("EXAMINE", "INBOX", true),
            command("UID SEARCH", "UID 1:*", true),
            command("UID FETCH", "5 (UID FLAGS BODY.PEEK[])", true),
            command("LOGOUT", "", true),
        ];

        assert!(read_only_violations(&walk).is_empty());
    }

    #[test]
    fn flags_mutating_verbs() {
        let verbs = [
            "SELECT",
            "STORE",
            "UID STORE",
            "EXPUNGE",
            "UID EXPUNGE",
            "COPY",
            "UID COPY",
            "MOVE",
            "UID MOVE",
            "APPEND",
            "DELETE",
            "CREATE",
            "RENAME",
            "SUBSCRIBE",
            "CLOSE",
        ];

        for verb in verbs {
            let violations = read_only_violations(&[command(verb, "INBOX", true)]);
            assert_eq!(violations.len(), 1, "{verb}");
        }
    }

    #[test]
    fn flags_fetch_without_peek() {
        for arguments in ["5 (BODY[])", "5 RFC822", "5 (BODY[TEXT])"] {
            let violations = read_only_violations(&[command("UID FETCH", arguments, true)]);
            assert_eq!(violations.len(), 1, "{arguments}");
        }

        let peek = command("UID FETCH", "5 (RFC822.SIZE BODY.PEEK[HEADER])", true);
        assert!(read_only_violations(&[peek]).is_empty());
    }

    #[test]
    fn flags_credentials_before_tls() {
        let violations = read_only_violations(&[command("LOGIN", "user secret", false)]);

        assert_eq!(violations.len(), 1);
        assert!(!violations[0].contains("secret"));
    }
}
