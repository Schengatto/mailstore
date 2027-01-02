use std::error::Error;
use std::path::Path;
use std::process::Command;

const EXIT_FAILURE: i32 = 2;

fn guard_binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
}

#[test]
fn exits_two_and_prints_usage_without_a_command() -> Result<(), Box<dyn Error>> {
    let output = guard_binary().output()?;
    assert_eq!(output.status.code(), Some(EXIT_FAILURE));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "usage: cargo guard\n"
    );
    Ok(())
}

#[test]
fn finds_the_repository_root_from_a_subdirectory() -> Result<(), Box<dyn Error>> {
    let source_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let output = guard_binary()
        .arg("guard")
        .current_dir(source_directory)
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("guard failed"), "{stderr}");
    assert_ne!(output.status.code(), Some(EXIT_FAILURE));
    Ok(())
}
