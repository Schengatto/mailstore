use std::collections::BTreeSet;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::workspace_lint_flags;

const EXPECTED_LINTS: [&str; 6] = [
    "clippy::too_many_lines",
    "clippy::cognitive_complexity",
    "clippy::excessive_nesting",
    "clippy::too_many_arguments",
    "clippy::unwrap_used",
    "clippy::expect_used",
];

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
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

fn function_line(fixture_source: &str, function_name: &str) -> u64 {
    let declaration = format!("fn {function_name}(");
    fixture_source
        .lines()
        .position(|line| line.contains(&declaration))
        .map_or(0, |index| index as u64 + 1)
}

#[test]
fn fixture_trips_every_configured_clippy_lint() -> Result<(), Box<dyn Error>> {
    let root = repository_root();
    let root_manifest = std::fs::read_to_string(root.join("Cargo.toml"))?;
    let flags = workspace_lint_flags(&root_manifest)?;
    let output = Command::new(env!("CARGO"))
        .current_dir(&root)
        .env_remove("CLIPPY_CONF_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args(["clippy", "--manifest-path"])
        .arg(root.join("xtask/fixtures/clippy-violations/Cargo.toml"))
        .args(["--target-dir", "target/clippy-fixture"])
        .args(["--message-format=json", "--quiet", "--"])
        .args(
            flags
                .iter()
                .map(|flag| as_warning_flag(flag))
                .flat_map(|flag| flag.split(' ').map(str::to_owned).collect::<Vec<_>>()),
        )
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "nested clippy failed with {}: {stderr}",
        output.status
    );
    let codes = reported_lint_codes(&output.stdout);
    for expected in EXPECTED_LINTS {
        assert!(
            codes.contains(expected),
            "fixture did not trip {expected}; got {codes:?}; stderr: {stderr}"
        );
    }
    Ok(())
}

#[test]
fn nesting_threshold_flags_method_at_four_blocks_and_free_function_at_five()
-> Result<(), Box<dyn Error>> {
    let root = repository_root();
    let fixture = root.join("xtask/fixtures/clippy-violations");
    let fixture_source = std::fs::read_to_string(fixture.join("src/lib.rs"))?;
    let output = Command::new(env!("CARGO"))
        .current_dir(&root)
        .env_remove("CLIPPY_CONF_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args(["clippy", "--manifest-path"])
        .arg(fixture.join("Cargo.toml"))
        .args(["--target-dir", "target/clippy-fixture"])
        .args(["--message-format=json", "--quiet", "--"])
        .args(["-W", "clippy::excessive_nesting"])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let flagged = lint_start_lines(&output.stdout, "clippy::excessive_nesting");
    let method = function_line(&fixture_source, "deep_method");
    let unwrap_function = function_line(&fixture_source, "unwrap_function");
    let free_function = function_line(&fixture_source, "deep_free_function");
    assert_eq!(flagged.len(), 2, "flagged lines: {flagged:?}");
    assert!(
        (method..unwrap_function).contains(&flagged[0]),
        "flagged lines: {flagged:?}"
    );
    assert!(flagged[1] > free_function, "flagged lines: {flagged:?}");
    Ok(())
}
