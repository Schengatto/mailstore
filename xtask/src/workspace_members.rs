use crate::file_system::{child_directories, read_text, slash_path};
use crate::guard_error::GuardError;
use crate::thresholds::Violation;
use crate::workspace_lints::declares_workspace_lints;
use std::path::{Path, PathBuf};

pub fn member_manifest_violations(root: &Path) -> Result<Vec<Violation>, GuardError> {
    let mut violations = Vec::new();
    for member in workspace_members(root)? {
        let manifest_path = member.join("Cargo.toml");
        if !declares_workspace_lints(&read_text(&manifest_path)?) {
            violations.push(Violation {
                path: PathBuf::from(slash_path(root, &manifest_path)),
                line: None,
                message: "missing [lints] workspace = true".to_owned(),
            });
        }
    }
    Ok(violations)
}

fn workspace_members(root: &Path) -> Result<Vec<PathBuf>, GuardError> {
    let path = root.join("Cargo.toml");
    let manifest: toml::Table = read_text(&path)?
        .parse()
        .map_err(|source| GuardError::Toml {
            path: path.clone(),
            source,
        })?;
    let patterns = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members")?.as_array())
        .ok_or_else(|| GuardError::MissingKey {
            path,
            key: "workspace.members".to_owned(),
        })?;
    let mut members = Vec::new();
    for pattern in patterns.iter().filter_map(toml::Value::as_str) {
        members.extend(expand_member_pattern(root, pattern)?);
    }
    Ok(members)
}

fn expand_member_pattern(root: &Path, pattern: &str) -> Result<Vec<PathBuf>, GuardError> {
    match pattern.strip_suffix("/*") {
        Some(parent) => Ok(child_directories(&root.join(parent))?
            .into_iter()
            .filter(|child| child.join("Cargo.toml").is_file())
            .collect()),
        None => Ok(vec![root.join(pattern)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_tree::TempTree;

    const LINTED_MANIFEST: &str = "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n";

    #[test]
    fn accepts_members_that_declare_workspace_lints() {
        let tree = TempTree::new("members-ok");
        tree.write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\", \"app\"]\n",
        );
        tree.write("crates/a/Cargo.toml", LINTED_MANIFEST);
        tree.write("app/Cargo.toml", LINTED_MANIFEST);
        assert!(member_manifest_violations(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn reports_member_without_workspace_lints() {
        let tree = TempTree::new("members-missing-lints");
        tree.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
        tree.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n");
        let violations = member_manifest_violations(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, PathBuf::from("crates/a/Cargo.toml"));
    }

    #[test]
    fn rejects_manifest_without_members() {
        let tree = TempTree::new("members-none");
        tree.write("Cargo.toml", "[workspace]\n");
        assert!(matches!(
            member_manifest_violations(tree.root()),
            Err(GuardError::MissingKey { .. })
        ));
    }
}
