use crate::guard_error::GuardError;
use std::path::PathBuf;
use toml::Table;

const LINT_TABLES: [(&str, &str); 2] = [("clippy", "clippy::"), ("rust", "")];

struct LintEntry {
    priority: i64,
    flag: String,
}

pub fn workspace_lint_flags(root_manifest: &str) -> Result<Vec<String>, GuardError> {
    let manifest: Table = root_manifest.parse().map_err(|source| GuardError::Toml {
        path: manifest_path(),
        source,
    })?;
    let mut entries = Vec::new();
    for (table_name, lint_prefix) in LINT_TABLES {
        collect_entries(&manifest, table_name, lint_prefix, &mut entries)?;
    }
    entries.sort_by_key(|entry| entry.priority);
    Ok(entries.into_iter().map(|entry| entry.flag).collect())
}

pub fn declares_workspace_lints(member_manifest: &str) -> bool {
    member_manifest
        .parse::<Table>()
        .ok()
        .and_then(|manifest| manifest.get("lints")?.get("workspace")?.as_bool())
        .unwrap_or(false)
}

fn collect_entries(
    manifest: &Table,
    table_name: &str,
    lint_prefix: &str,
    entries: &mut Vec<LintEntry>,
) -> Result<(), GuardError> {
    let Some(lints) = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("lints")?.get(table_name)?.as_table())
    else {
        return Ok(());
    };
    for (name, value) in lints {
        entries.push(parse_entry(name, value, lint_prefix)?);
    }
    Ok(())
}

fn parse_entry(
    name: &str,
    value: &toml::Value,
    lint_prefix: &str,
) -> Result<LintEntry, GuardError> {
    let level = value
        .as_str()
        .or_else(|| value.get("level")?.as_str())
        .and_then(level_flag)
        .ok_or_else(|| GuardError::MissingKey {
            path: manifest_path(),
            key: format!("{name}.level"),
        })?;
    let priority = value
        .get("priority")
        .and_then(toml::Value::as_integer)
        .unwrap_or(0);
    Ok(LintEntry {
        priority,
        flag: format!("{level} {lint_prefix}{name}"),
    })
}

fn level_flag(level: &str) -> Option<&'static str> {
    match level {
        "allow" => Some("-A"),
        "warn" => Some("-W"),
        "deny" => Some("-D"),
        "forbid" => Some("-F"),
        _ => None,
    }
}

fn manifest_path() -> PathBuf {
    PathBuf::from("Cargo.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_level_becomes_warn_flag() {
        let manifest = "[workspace.lints.clippy]\nunwrap_used = \"warn\"\n";
        assert_eq!(
            workspace_lint_flags(manifest).unwrap(),
            vec!["-W clippy::unwrap_used"]
        );
    }

    #[test]
    fn table_level_deny_becomes_deny_flag() {
        let manifest =
            "[workspace.lints.clippy]\nexpect_used = { level = \"deny\", priority = 1 }\n";
        assert_eq!(
            workspace_lint_flags(manifest).unwrap(),
            vec!["-D clippy::expect_used"]
        );
    }

    #[test]
    fn rust_lints_have_no_clippy_prefix() {
        let manifest = "[workspace.lints.rust]\nunsafe_code = \"forbid\"\n";
        assert_eq!(
            workspace_lint_flags(manifest).unwrap(),
            vec!["-F unsafe_code"]
        );
    }

    #[test]
    fn flags_are_ordered_by_priority() {
        let manifest = "[workspace.lints.clippy]\n\
            all = { level = \"allow\", priority = 5 }\n\
            pedantic = { level = \"warn\", priority = -1 }\n";
        assert_eq!(
            workspace_lint_flags(manifest).unwrap(),
            vec!["-W clippy::pedantic", "-A clippy::all"]
        );
    }

    #[test]
    fn manifest_without_lints_yields_no_flags() {
        assert!(workspace_lint_flags("[workspace]\n").unwrap().is_empty());
    }

    #[test]
    fn unknown_level_is_rejected() {
        let manifest = "[workspace.lints.clippy]\nunwrap_used = \"loud\"\n";
        assert!(matches!(
            workspace_lint_flags(manifest),
            Err(GuardError::MissingKey { .. })
        ));
    }

    #[test]
    fn invalid_toml_is_rejected() {
        assert!(matches!(
            workspace_lint_flags("[workspace"),
            Err(GuardError::Toml { .. })
        ));
    }

    #[test]
    fn member_with_workspace_lints_is_detected() {
        assert!(declares_workspace_lints("[lints]\nworkspace = true\n"));
    }

    #[test]
    fn member_without_lints_table_is_not_detected() {
        assert!(!declares_workspace_lints("[package]\nname = \"x\"\n"));
    }

    #[test]
    fn member_with_workspace_lints_disabled_is_not_detected() {
        assert!(!declares_workspace_lints("[lints]\nworkspace = false\n"));
    }
}
