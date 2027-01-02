use std::collections::BTreeSet;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use xtask::workspace_lint_flags;

const EXPECTED_LINTS: [&str; 6] = [
    "clippy::too_many_lines",
    "clippy::cognitive_complexity",
    "clippy::excessive_nesting",
    "clippy::too_many_arguments",
    "clippy::unwrap_used",
    "clippy::expect_used",
];

const FIXTURE_MANIFEST: &str = "xtask/fixtures/clippy-violations/Cargo.toml";
const FIXTURE_SOURCE: &str = "xtask/fixtures/clippy-violations/src/lib.rs";

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask manifest directory has no parent".into())
}

fn run_fixture_clippy(root: &Path, lint_arguments: &[String]) -> Result<Output, Box<dyn Error>> {
    let output = Command::new(env!("CARGO"))
        .current_dir(root)
        .env_remove("CLIPPY_CONF_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args(["clippy", "--manifest-path"])
        .arg(root.join(FIXTURE_MANIFEST))
        .args(["--target-dir", "target/clippy-fixture"])
        .args(["--message-format=json", "--quiet", "--"])
        .args(lint_arguments)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "nested clippy failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output)
}

fn warn_arguments(lints: &[&str]) -> Vec<String> {
    lints
        .iter()
        .flat_map(|lint| ["-W".to_owned(), (*lint).to_owned()])
        .collect()
}

fn as_warning_flag(flag: &str) -> String {
    match flag.split_once(' ') {
        Some(("-D" | "-F", lint)) => format!("-W {lint}"),
        _ => flag.to_owned(),
    }
}

fn reported_lint_codes(output: &[u8]) -> BTreeSet<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|message| {
            message["message"]["code"]["code"]
                .as_str()
                .map(str::to_owned)
        })
        .collect()
}

fn lint_start_lines(output: &[u8], lint_code: &str) -> Vec<u64> {
    String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["message"]["code"]["code"] == lint_code)
        .filter_map(|message| message["message"]["spans"][0]["line_start"].as_u64())
        .collect()
}

fn function_line(fixture_source: &str, function_name: &str) -> Result<u64, Box<dyn Error>> {
    let declaration = format!("fn {function_name}(");
    fixture_source
        .lines()
        .position(|line| line.contains(&declaration))
        .map(|index| index as u64 + 1)
        .ok_or_else(|| format!("fixture has no function {function_name}").into())
}

#[test]
fn fixture_trips_every_configured_clippy_lint() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let root_manifest = std::fs::read_to_string(root.join("Cargo.toml"))?;
    let flags = workspace_lint_flags(&root_manifest)?;
    let arguments: Vec<String> = flags
        .iter()
        .map(|flag| as_warning_flag(flag))
        .flat_map(|flag| flag.split(' ').map(str::to_owned).collect::<Vec<_>>())
        .collect();
    let output = run_fixture_clippy(&root, &arguments)?;
    let codes = reported_lint_codes(&output.stdout);
    for expected in EXPECTED_LINTS {
        assert!(
            codes.contains(expected),
            "fixture did not trip {expected}; got {codes:?}"
        );
    }
    Ok(())
}

#[test]
fn size_thresholds_flag_only_the_function_one_step_over_each_limit() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let fixture_source = std::fs::read_to_string(root.join(FIXTURE_SOURCE))?;
    let lints = [
        ("clippy::too_many_lines", "long_function"),
        ("clippy::cognitive_complexity", "complex_function"),
        ("clippy::too_many_arguments", "wide_function"),
    ];
    let output = run_fixture_clippy(&root, &warn_arguments(&lints.map(|(lint, _)| lint)))?;
    for (lint, over_limit_function) in lints {
        let expected = function_line(&fixture_source, over_limit_function)?;
        assert_eq!(
            lint_start_lines(&output.stdout, lint),
            vec![expected],
            "{lint} must flag only {over_limit_function}"
        );
    }
    Ok(())
}

#[test]
fn nesting_threshold_flags_method_at_four_blocks_and_free_function_at_five()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let fixture_source = std::fs::read_to_string(root.join(FIXTURE_SOURCE))?;
    let output = run_fixture_clippy(&root, &warn_arguments(&["clippy::excessive_nesting"]))?;
    let flagged = lint_start_lines(&output.stdout, "clippy::excessive_nesting");
    let method = function_line(&fixture_source, "deep_method")?;
    let unwrap_function = function_line(&fixture_source, "unwrap_function")?;
    let free_function = function_line(&fixture_source, "deep_free_function")?;
    assert_eq!(flagged.len(), 2, "flagged lines: {flagged:?}");
    assert!(
        (method..unwrap_function).contains(&flagged[0]),
        "flagged lines: {flagged:?}"
    );
    assert!(flagged[1] > free_function, "flagged lines: {flagged:?}");
    Ok(())
}
