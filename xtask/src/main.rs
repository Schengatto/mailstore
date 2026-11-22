use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask guard";

fn main() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
