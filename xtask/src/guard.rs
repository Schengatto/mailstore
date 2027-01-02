use crate::config_mirror::{ESLINT_CONFIG, check_clippy_config, check_eslint_config};
use crate::file_system::{read_text, rust_files_under, slash_path};
use crate::guard_config::{SourceFacts, SourceGuardConfig, load_config, stale_entry_violations};
use crate::guard_error::GuardError;
use crate::release_versions::release_version_violations;
use crate::rust_source::{code_line_count, comment_lines};
use crate::thresholds::{CLEAN_CODE, Violation};
use crate::workspace_members::member_manifest_violations;
use std::path::{Path, PathBuf};

const SCANNED_DIRECTORIES: [&str; 3] = ["crates", "app/src-tauri", "xtask"];
const CLIPPY_CONFIG: &str = "clippy.toml";

pub fn run_guard(repo_root: &Path) -> Result<Vec<Violation>, GuardError> {
    let config = load_config(repo_root)?;
    let mut violations = member_manifest_violations(repo_root)?;
    violations.extend(release_version_violations(repo_root)?);
    violations.extend(config_mirror_violations(repo_root)?);
    let mut scanned = Vec::new();
    for directory in SCANNED_DIRECTORIES {
        for file in rust_files_under(repo_root, &repo_root.join(directory))? {
            let facts = read_facts(repo_root, &file)?;
            violations.extend(source_violations(&facts, &config));
            scanned.push(facts);
        }
    }
    violations.extend(stale_entry_violations(&config, &scanned));
    Ok(violations)
}

fn config_mirror_violations(repo_root: &Path) -> Result<Vec<Violation>, GuardError> {
    let clippy_messages =
        check_clippy_config(&read_text(&repo_root.join(CLIPPY_CONFIG))?, &CLEAN_CODE);
    let eslint_messages =
        check_eslint_config(&read_text(&repo_root.join(ESLINT_CONFIG))?, &CLEAN_CODE)?;
    let clippy = clippy_messages
        .into_iter()
        .map(|message| violation(CLIPPY_CONFIG, None, message));
    let eslint = eslint_messages
        .into_iter()
        .map(|message| violation(ESLINT_CONFIG, None, message));
    Ok(clippy.chain(eslint).collect())
}

fn read_facts(repo_root: &Path, file: &Path) -> Result<SourceFacts, GuardError> {
    let source = read_text(file)?;
    Ok(SourceFacts {
        path: slash_path(repo_root, file),
        comment_lines: comment_lines(&source),
        code_lines: code_line_count(&source),
    })
}

fn source_violations(facts: &SourceFacts, config: &SourceGuardConfig) -> Vec<Violation> {
    let mut violations = Vec::new();
    if !config.comment_allowlist.contains(&facts.path) {
        for line in &facts.comment_lines {
            let message = "comments are not allowed".to_owned();
            violations.push(violation(&facts.path, Some(*line), message));
        }
    }
    let exempt = is_exempt_from_file_length(&facts.path, config);
    if !exempt && facts.code_lines > CLEAN_CODE.file_lines {
        let message = format!(
            "{} code lines, limit {}",
            facts.code_lines, CLEAN_CODE.file_lines
        );
        violations.push(violation(&facts.path, None, message));
    }
    violations
}

fn is_exempt_from_file_length(path: &str, config: &SourceGuardConfig) -> bool {
    config.file_length_debt.contains(path) || path.split('/').any(|segment| segment == "tests")
}

fn violation(path: &str, line: Option<usize>, message: String) -> Violation {
    Violation {
        path: PathBuf::from(path),
        line,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard_config::GUARD_CONFIG;
    use crate::release_fixtures::write_aligned_release_files;
    use crate::temp_tree::TempTree;

    const MEMBER_MANIFEST: &str = "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n";
    const CLIPPY: &str = "too-many-lines-threshold = 40\n\
        cognitive-complexity-threshold = 10\n\
        excessive-nesting-threshold = 5\n\
        too-many-arguments-threshold = 4\n";
    const ESLINT: &str = "{\"maxLines\":180,\"maxLinesPerFunction\":40,\"complexity\":10,\"maxDepth\":3,\"maxParams\":4}";

    fn repo_with_guard_config(name: &str, guard_config: &str) -> TempTree {
        let tree = TempTree::new(name);
        write_aligned_release_files(&tree);
        tree.write("crates/a/Cargo.toml", MEMBER_MANIFEST);
        tree.write("clippy.toml", CLIPPY);
        tree.write("app/ui/eslint.clean-code.json", ESLINT);
        tree.write(GUARD_CONFIG, guard_config);
        tree
    }

    fn repo(name: &str) -> TempTree {
        repo_with_guard_config(name, "{\"commentAllowlist\":[],\"fileLengthDebt\":[]}")
    }

    fn long_source() -> String {
        "let x = 1;\n".repeat(CLEAN_CODE.file_lines + 1)
    }

    #[test]
    fn accepts_clean_repository() {
        let tree = repo("guard-clean");
        tree.write("crates/a/src/lib.rs", "pub fn a() {}\n");
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn reports_comment_outside_allowlist() {
        let tree = repo("guard-comment");
        tree.write("crates/a/src/lib.rs", "pub fn a() {}\n// no\n");
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(
            violations[0].to_string(),
            "crates/a/src/lib.rs:2: comments are not allowed"
        );
    }

    #[test]
    fn accepts_comment_in_allowlisted_file() {
        let tree = repo_with_guard_config(
            "guard-allowlist",
            "{\"commentAllowlist\":[\"crates/a/src/lib.rs\"],\"fileLengthDebt\":[]}",
        );
        tree.write("crates/a/src/lib.rs", "// allowed\n");
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn reports_file_over_180_code_lines() {
        let tree = repo("guard-long");
        tree.write("crates/a/src/lib.rs", &long_source());
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("181"));
    }

    #[test]
    fn accepts_file_in_file_length_debt() {
        let tree = repo_with_guard_config(
            "guard-debt",
            "{\"commentAllowlist\":[],\"fileLengthDebt\":[\"crates/a/src/lib.rs\"]}",
        );
        tree.write("crates/a/src/lib.rs", &long_source());
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn exempts_tests_directory_from_file_length_but_not_comments() {
        let tree = repo("guard-tests-dir");
        tree.write("crates/a/tests/long.rs", &(long_source() + "// no\n"));
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, Some(182));
    }

    #[test]
    fn exempts_nested_files_of_a_tests_directory() {
        let tree = repo("guard-tests-nested");
        tree.write("crates/a/tests/common/long.rs", &long_source());
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn accepts_file_of_exactly_180_code_lines() {
        let tree = repo("guard-at-limit");
        tree.write("crates/a/src/lib.rs", &"let x = 1;\n".repeat(180));
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn reports_stale_allowlist_and_debt_entries() {
        let tree = repo_with_guard_config(
            "guard-stale",
            "{\"commentAllowlist\":[\"crates/a/src/lib.rs\"],\"fileLengthDebt\":[\"crates/a/src/gone.rs\"]}",
        );
        tree.write("crates/a/src/lib.rs", "pub fn a() {}\n");
        let messages: Vec<String> = run_guard(tree.root())
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            messages,
            vec![
                "source-guard.json: stale commentAllowlist entry crates/a/src/lib.rs: it holds no comments",
                "source-guard.json: stale fileLengthDebt entry crates/a/src/gone.rs: it matches no scanned Rust file",
            ]
        );
    }

    #[test]
    fn reports_member_without_workspace_lints() {
        let tree = repo("guard-no-lints");
        tree.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n");
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, PathBuf::from("crates/a/Cargo.toml"));
    }

    #[test]
    fn reports_relaxed_clippy_threshold() {
        let tree = repo("guard-relaxed");
        tree.write("clippy.toml", &CLIPPY.replace("= 40", "= 41"));
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, PathBuf::from("clippy.toml"));
    }

    #[test]
    fn scans_source_module_named_target() {
        let tree = repo("guard-source-target");
        tree.write(
            "crates/a/src/target/mod.rs",
            "// no
",
        );
        let violations = run_guard(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(
            violations[0].path,
            PathBuf::from("crates/a/src/target/mod.rs")
        );
    }

    #[test]
    fn skips_target_node_modules_and_fixtures() {
        let tree = repo("guard-skips");
        tree.write("crates/a/target/debug/x.rs", "// no\n");
        tree.write("crates/a/node_modules/m/x.rs", "// no\n");
        tree.write("xtask/fixtures/f/src/lib.rs", "// no\n");
        assert!(run_guard(tree.root()).unwrap().is_empty());
    }
}
