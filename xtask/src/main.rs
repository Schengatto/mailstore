use std::process::ExitCode;
use xtask::run_guard;

const USAGE: &str = "usage: cargo xtask guard";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("guard") => guard_command(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn guard_command() -> ExitCode {
    let outcome = std::env::current_dir()
        .map_err(|error| error.to_string())
        .and_then(|root| run_guard(&root).map_err(|error| error.to_string()));
    match outcome {
        Ok(violations) if violations.is_empty() => ExitCode::SUCCESS,
        Ok(violations) => {
            for violation in &violations {
                eprintln!("{violation}");
            }
            ExitCode::from(1)
        }
        Err(message) => {
            eprintln!("guard failed: {message}");
            ExitCode::from(2)
        }
    }
}
