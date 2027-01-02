use crate::guard::run_guard;
use crate::guard_config::GUARD_CONFIG;
use crate::repository_root::find_repository_root;
use std::io::Write;
use std::path::Path;

const USAGE: &str = "usage: cargo guard";
pub const EXIT_SUCCESS: u8 = 0;
pub const EXIT_VIOLATIONS: u8 = 1;
pub const EXIT_FAILURE: u8 = 2;

pub fn run_cli(args: &[String], start_directory: &Path, errors: &mut dyn Write) -> u8 {
    match args.first().map(String::as_str) {
        Some("guard") => guard_command(start_directory, errors),
        _ => {
            let _ = writeln!(errors, "{USAGE}");
            EXIT_FAILURE
        }
    }
}

fn guard_command(start_directory: &Path, errors: &mut dyn Write) -> u8 {
    let Some(root) = find_repository_root(start_directory) else {
        let _ = writeln!(
            errors,
            "guard failed: no {GUARD_CONFIG} in {} or any parent",
            start_directory.display()
        );
        return EXIT_FAILURE;
    };
    match run_guard(&root) {
        Ok(violations) if violations.is_empty() => EXIT_SUCCESS,
        Ok(violations) => {
            for violation in &violations {
                let _ = writeln!(errors, "{violation}");
            }
            EXIT_VIOLATIONS
        }
        Err(error) => {
            let _ = writeln!(errors, "guard failed: {error}");
            EXIT_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_fixtures::write_aligned_release_files;
    use crate::temp_tree::TempTree;

    const MEMBER_MANIFEST: &str = "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n";
    const CLIPPY: &str = "too-many-lines-threshold = 40\n\
        cognitive-complexity-threshold = 10\n\
        excessive-nesting-threshold = 5\n\
        too-many-arguments-threshold = 4\n";
    const ESLINT: &str = "{\"maxLines\":180,\"maxLinesPerFunction\":40,\"complexity\":10,\"maxDepth\":3,\"maxParams\":4}";

    fn guard_args() -> Vec<String> {
        vec!["guard".to_owned()]
    }

    fn clean_repository(name: &str) -> TempTree {
        let tree = TempTree::new(name);
        write_aligned_release_files(&tree);
        tree.write("crates/a/Cargo.toml", MEMBER_MANIFEST);
        tree.write("crates/a/src/lib.rs", "pub fn a() {}\n");
        tree.write("clippy.toml", CLIPPY);
        tree.write("app/ui/eslint.clean-code.json", ESLINT);
        tree.write(
            GUARD_CONFIG,
            "{\"commentAllowlist\":[],\"fileLengthDebt\":[]}",
        );
        tree
    }

    fn run(args: &[String], directory: &Path) -> (u8, String) {
        let mut errors = Vec::new();
        let code = run_cli(args, directory, &mut errors);
        (code, String::from_utf8_lossy(&errors).into_owned())
    }

    #[test]
    fn exits_zero_for_clean_repository() {
        let tree = clean_repository("cli-clean");
        assert_eq!(
            run(&guard_args(), tree.root()),
            (EXIT_SUCCESS, String::new())
        );
    }

    #[test]
    fn exits_zero_from_a_subdirectory() {
        let tree = clean_repository("cli-subdirectory");
        let (code, errors) = run(&guard_args(), &tree.root().join("crates/a/src"));
        assert_eq!((code, errors.as_str()), (EXIT_SUCCESS, ""));
    }

    #[test]
    fn exits_one_and_prints_each_violation() {
        let tree = clean_repository("cli-violations");
        tree.write("crates/a/src/lib.rs", "pub fn a() {}\n// no\n");
        let (code, errors) = run(&guard_args(), tree.root());
        assert_eq!(code, EXIT_VIOLATIONS);
        assert_eq!(errors, "crates/a/src/lib.rs:2: comments are not allowed\n");
    }

    #[test]
    fn exits_two_for_unknown_command() {
        let tree = clean_repository("cli-usage");
        let (code, errors) = run(&["other".to_owned()], tree.root());
        assert_eq!(
            (code, errors.as_str()),
            (EXIT_FAILURE, "usage: cargo guard\n")
        );
    }

    #[test]
    fn exits_two_without_command() {
        let tree = clean_repository("cli-no-command");
        assert_eq!(run(&[], tree.root()).0, EXIT_FAILURE);
    }

    #[test]
    fn exits_two_when_repository_root_is_missing() {
        let tree = TempTree::new("cli-no-root");
        tree.write("crates/a/src/lib.rs", "");
        let (code, errors) = run(&guard_args(), &tree.root().join("crates/a"));
        assert_eq!(code, EXIT_FAILURE);
        assert!(
            errors.starts_with("guard failed: no source-guard.json"),
            "{errors}"
        );
    }

    #[test]
    fn exits_two_when_the_guard_cannot_run() {
        let tree = clean_repository("cli-broken");
        tree.write(GUARD_CONFIG, "not json");
        let (code, errors) = run(&guard_args(), tree.root());
        assert_eq!(code, EXIT_FAILURE);
        assert!(errors.starts_with("guard failed: invalid JSON"), "{errors}");
    }
}
