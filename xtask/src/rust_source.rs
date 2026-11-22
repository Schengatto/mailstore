use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::collections::HashSet;

const TEST_MODULE_MARKER: &str = "#[cfg(test)]";

struct LocatedToken {
    kind: TokenKind,
    first_line: usize,
    last_line: usize,
}

pub fn comment_lines(source: &str) -> Vec<usize> {
    locate_tokens(source)
        .into_iter()
        .filter(|token| is_comment(&token.kind))
        .map(|token| token.first_line)
        .collect()
}

pub fn code_line_count(source: &str) -> usize {
    let mut code_lines = HashSet::new();
    for token in locate_tokens(production_source(source)) {
        if !is_comment(&token.kind) && !matches!(token.kind, TokenKind::Whitespace) {
            code_lines.extend(token.first_line..=token.last_line);
        }
    }
    code_lines.len()
}

fn is_comment(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
    )
}

fn locate_tokens(source: &str) -> Vec<LocatedToken> {
    let mut line = 1;
    let mut offset = 0;
    tokenize(source, FrontmatterAllowed::No)
        .map(|token| {
            let end = offset + token.len as usize;
            let first_line = line;
            line += source[offset..end].matches('\n').count();
            offset = end;
            LocatedToken {
                kind: token.kind,
                first_line,
                last_line: line,
            }
        })
        .collect()
}

fn production_source(source: &str) -> &str {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        if line.trim() == TEST_MODULE_MARKER {
            return &source[..offset];
        }
        offset += line.len();
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_line_block_and_doc_comments() {
        let source = "// a\n/* b */\n/// c\n//! d\n";
        assert_eq!(comment_lines(source), vec![1, 2, 3, 4]);
    }

    #[test]
    fn ignores_comment_markers_inside_strings() {
        let source = "let a = \"https://x\";\nlet b = r#\"// x\"#;\nlet c = b\"//\";\n";
        assert!(comment_lines(source).is_empty());
    }

    #[test]
    fn survives_lifetimes_and_char_literals() {
        let source = "fn f<'a>(s: &'a str) -> char { '/' }\nlet q = '\"'; // z\n";
        assert_eq!(comment_lines(source), vec![2]);
    }

    #[test]
    fn counts_only_code_lines() {
        let source = "// header\n\nfn a() {\n    /* gone */\n    1\n}\n";
        assert_eq!(code_line_count(source), 3);
    }

    #[test]
    fn stops_counting_at_cfg_test() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\n";
        assert_eq!(code_line_count(source), 1);
    }

    #[test]
    fn counts_crlf_like_lf() {
        let source = "// header\n\nfn a() {\n    let s = \"x\";\n}\n";
        let crlf_source = source.replace('\n', "\r\n");
        assert_eq!(code_line_count(&crlf_source), code_line_count(source));
        assert_eq!(comment_lines(&crlf_source), comment_lines(source));
    }

    #[test]
    fn counts_every_line_of_multiline_strings() {
        let source = "let s = \"a\nb\nc\";\n";
        assert_eq!(code_line_count(source), 3);
    }
}
