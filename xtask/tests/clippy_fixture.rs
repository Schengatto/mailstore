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
