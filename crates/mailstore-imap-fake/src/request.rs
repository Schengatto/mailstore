use std::iter::Peekable;
use std::str::Chars;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub tag: String,
    pub verb: String,
    pub arguments: Vec<String>,
    pub raw_arguments: String,
}

pub(crate) fn parse_request(line: &str) -> Option<Request> {
    let (tag, after_tag) = split_word(line.trim_end_matches(['\r', '\n']))?;
    let (first_word, after_first) = split_word(after_tag)?;
    let (verb, raw_arguments) = if first_word.eq_ignore_ascii_case("UID") {
        let (subcommand, rest) = split_word(after_first)?;
        (format!("UID {}", subcommand.to_uppercase()), rest)
    } else {
        (first_word.to_uppercase(), after_first)
    };
    Some(Request {
        tag: tag.to_owned(),
        verb,
        arguments: tokenize(raw_arguments),
        raw_arguments: raw_arguments.to_owned(),
    })
}

fn split_word(text: &str) -> Option<(&str, &str)> {
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let (word, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
    Some((word, rest.trim_start()))
}

fn tokenize(text: &str) -> Vec<String> {
    let mut chars = text.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(&next) = chars.peek() {
        match next {
            ' ' => {
                chars.next();
            }
            '"' => tokens.push(read_quoted(&mut chars)),
            '(' => tokens.push(read_group(&mut chars)),
            _ => tokens.push(read_atom(&mut chars)),
        }
    }
    tokens
}

fn read_quoted(chars: &mut Peekable<Chars>) -> String {
    chars.next();
    let mut value = String::new();
    while let Some(character) = chars.next() {
        match character {
            '"' => break,
            '\\' => value.extend(chars.next()),
            other => value.push(other),
        }
    }
    value
}

fn read_group(chars: &mut Peekable<Chars>) -> String {
    let mut group = String::new();
    let mut depth = 0usize;
    for character in chars.by_ref() {
        group.push(character);
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    group
}

fn read_atom(chars: &mut Peekable<Chars>) -> String {
    let mut atom = String::new();
    while let Some(character) = chars.next_if(|character| *character != ' ') {
        atom.push(character);
    }
    atom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(tag: &str, verb: &str, arguments: &[&str], raw_arguments: &str) -> Option<Request> {
        Some(Request {
            tag: tag.to_owned(),
            verb: verb.to_owned(),
            arguments: arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect(),
            raw_arguments: raw_arguments.to_owned(),
        })
    }

    #[test]
    fn parses_tag_verb_and_quoted_arguments() {
        assert_eq!(
            parse_request(
                "A1 EXAMINE \"Archive/2024\"
"
            ),
            request("A1", "EXAMINE", &["Archive/2024"], "\"Archive/2024\"")
        );
        assert_eq!(
            parse_request(
                "A2 LOGIN \"user\" \"pa\\\"ss\"
"
            ),
            request("A2", "LOGIN", &["user", "pa\"ss"], "\"user\" \"pa\\\"ss\"")
        );
    }

    #[test]
    fn joins_uid_prefix_into_verb() {
        assert_eq!(
            parse_request(
                "A3 uid fetch 5 (UID FLAGS BODY.PEEK[])
"
            ),
            request(
                "A3",
                "UID FETCH",
                &["5", "(UID FLAGS BODY.PEEK[])"],
                "5 (UID FLAGS BODY.PEEK[])"
            )
        );
    }
}
