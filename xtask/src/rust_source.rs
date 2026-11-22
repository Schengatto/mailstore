use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::collections::HashSet;

const TEST_ATTRIBUTE: [&str; 7] = ["#", "[", "cfg", "(", "test", ")", "]"];

struct LocatedToken<'source> {
    kind: TokenKind,
    text: &'source str,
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
    let tokens: Vec<LocatedToken> = locate_tokens(source)
        .into_iter()
        .filter(|token| !is_comment(&token.kind) && !matches!(token.kind, TokenKind::Whitespace))
        .collect();
    let mut code_lines = HashSet::new();
    let mut index = 0;
    while index < tokens.len() {
        if let Some(module_end) = test_module_end(&tokens, index) {
            index = module_end + 1;
        } else {
            code_lines.extend(tokens[index].first_line..=tokens[index].last_line);
            index += 1;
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

fn locate_tokens(source: &str) -> Vec<LocatedToken<'_>> {
    let mut line = 1;
    let mut offset = 0;
    tokenize(source, FrontmatterAllowed::No)
        .map(|token| {
            let end = offset + token.len as usize;
            let text = &source[offset..end];
            let first_line = line;
            line += text.matches('\n').count();
            offset = end;
            LocatedToken {
                kind: token.kind,
                text,
                first_line,
                last_line: line,
            }
        })
        .collect()
}

fn test_module_end(tokens: &[LocatedToken], start: usize) -> Option<usize> {
    let attribute_matches = TEST_ATTRIBUTE.iter().enumerate().all(|(offset, text)| {
        tokens
            .get(start + offset)
            .is_some_and(|token| token.text == *text)
    });
    let module_keyword = start + TEST_ATTRIBUTE.len();
    let body_start = module_keyword + 2;
    let declares_module = tokens
        .get(module_keyword)
        .is_some_and(|token| token.text == "mod")
        && tokens
            .get(module_keyword + 1)
            .is_some_and(|token| matches!(token.kind, TokenKind::Ident))
        && tokens
            .get(body_start)
            .is_some_and(|token| token.text == "{");
    if !(attribute_matches && declares_module) {
        return None;
    }
    matching_brace(tokens, body_start)
}

fn matching_brace(tokens: &[LocatedToken], open_index: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(open_index) {
        match token.text {
            "{" => depth += 1,
            "}" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(index);
        }
    }
    None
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
    fn flags_outer_and_inner_block_doc_comments() {
        let source = "/** a */\n/*! b */\n";
        assert_eq!(comment_lines(source), vec![1, 2]);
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
    fn ignores_multiline_block_comment_but_counts_code_after_it() {
        let source = "/* a\nb\nc */ let x = 1;\n";
        assert_eq!(code_line_count(source), 1);
    }

    #[test]
    fn stops_counting_inside_cfg_test_module() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\n";
        assert_eq!(code_line_count(source), 1);
    }

    #[test]
    fn counts_code_after_test_module() {
        let source =
            "#[cfg(test)]\nmod tests {\n    fn b() { if true { } }\n}\nfn a() {}\nfn c() {}\n";
        assert_eq!(code_line_count(source), 2);
    }

    #[test]
    fn counts_code_after_cfg_test_use_at_top() {
        let source = "#[cfg(test)]\nuse std::fmt;\nfn a() {}\nfn b() {}\n";
        assert_eq!(code_line_count(source), 4);
    }

    #[test]
    fn ignores_cfg_test_text_inside_strings() {
        let source = "let s = \"a\n#[cfg(test)]\nmod tests {\";\nfn b() {}\n";
        assert_eq!(code_line_count(source), 4);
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
