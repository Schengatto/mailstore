use crate::file_system::read_text;
use crate::guard_error::GuardError;
use crate::thresholds::{CLEAN_CODE, Violation};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub const GUARD_CONFIG: &str = "source-guard.json";

pub struct SourceGuardConfig {
    pub comment_allowlist: BTreeSet<String>,
    pub file_length_debt: BTreeSet<String>,
}

pub struct SourceFacts {
    pub path: String,
    pub comment_lines: Vec<usize>,
    pub code_lines: usize,
}

pub fn load_config(repo_root: &Path) -> Result<SourceGuardConfig, GuardError> {
    let path = repo_root.join(GUARD_CONFIG);
    let json: Value =
        serde_json::from_str(&read_text(&path)?).map_err(|source| GuardError::Json {
            path: path.clone(),
            source,
        })?;
    Ok(SourceGuardConfig {
        comment_allowlist: string_set(&json, &path, "commentAllowlist")?,
        file_length_debt: string_set(&json, &path, "fileLengthDebt")?,
    })
}

struct StaleRule<'a> {
    list: &'a str,
    entries: &'a BTreeSet<String>,
    is_needed: fn(&SourceFacts) -> bool,
    unneeded_reason: &'a str,
}

pub fn stale_entry_violations(config: &SourceGuardConfig, facts: &[SourceFacts]) -> Vec<Violation> {
    let by_path: HashMap<&str, &SourceFacts> = facts
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let allowlist = StaleRule {
        list: "commentAllowlist",
        entries: &config.comment_allowlist,
        is_needed: |file| !file.comment_lines.is_empty(),
        unneeded_reason: "holds no comments",
    };
    let debt = StaleRule {
        list: "fileLengthDebt",
        entries: &config.file_length_debt,
        is_needed: |file| file.code_lines > CLEAN_CODE.file_lines,
        unneeded_reason: "is within the file length limit",
    };
    let mut violations = stale_entries(&allowlist, &by_path);
    violations.extend(stale_entries(&debt, &by_path));
    violations
}

fn stale_entries(rule: &StaleRule, by_path: &HashMap<&str, &SourceFacts>) -> Vec<Violation> {
    rule.entries
        .iter()
        .filter_map(|entry| {
            let reason = match by_path.get(entry.as_str()) {
                None => "matches no scanned Rust file",
                Some(file) if !(rule.is_needed)(file) => rule.unneeded_reason,
                Some(_) => return None,
            };
            Some(Violation {
                path: PathBuf::from(GUARD_CONFIG),
                line: None,
                message: format!("stale {} entry {entry}: it {reason}", rule.list),
            })
        })
        .collect()
}

fn string_set(json: &Value, path: &Path, key: &str) -> Result<BTreeSet<String>, GuardError> {
    let items = json
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| GuardError::MissingKey {
            path: path.to_path_buf(),
            key: key.to_owned(),
        })?;
    Ok(items
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(allowlist: &[&str], debt: &[&str]) -> SourceGuardConfig {
        let set = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect();
        SourceGuardConfig {
            comment_allowlist: set(allowlist),
            file_length_debt: set(debt),
        }
    }

    fn facts(path: &str, comment_lines: Vec<usize>, code_lines: usize) -> SourceFacts {
        SourceFacts {
            path: path.to_owned(),
            comment_lines,
            code_lines,
        }
    }

    fn messages(violations: Vec<Violation>) -> Vec<String> {
        violations
            .into_iter()
            .map(|found| found.to_string())
            .collect()
    }

    #[test]
    fn accepts_entries_that_are_still_needed() {
        let config = config(&["a.rs"], &["b.rs"]);
        let files = [facts("a.rs", vec![3], 10), facts("b.rs", vec![], 181)];
        assert!(stale_entry_violations(&config, &files).is_empty());
    }

    #[test]
    fn reports_entries_matching_no_file() {
        let config = config(&["gone.rs"], &["lost.rs"]);
        let found = messages(stale_entry_violations(&config, &[]));
        assert_eq!(
            found,
            vec![
                "source-guard.json: stale commentAllowlist entry gone.rs: it matches no scanned Rust file",
                "source-guard.json: stale fileLengthDebt entry lost.rs: it matches no scanned Rust file",
            ]
        );
    }

    #[test]
    fn reports_allowlisted_file_without_comments() {
        let config = config(&["a.rs"], &[]);
        let found = messages(stale_entry_violations(&config, &[facts("a.rs", vec![], 5)]));
        assert_eq!(
            found,
            vec!["source-guard.json: stale commentAllowlist entry a.rs: it holds no comments"]
        );
    }

    #[test]
    fn reports_debt_file_within_limit_but_not_one_over_it() {
        let config = config(&[], &["at.rs", "over.rs"]);
        let files = [
            facts("at.rs", vec![], CLEAN_CODE.file_lines),
            facts("over.rs", vec![], CLEAN_CODE.file_lines + 1),
        ];
        let found = messages(stale_entry_violations(&config, &files));
        assert_eq!(
            found,
            vec![
                "source-guard.json: stale fileLengthDebt entry at.rs: it is within the file length limit"
            ]
        );
    }
}
