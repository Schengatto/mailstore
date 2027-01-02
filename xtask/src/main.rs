use std::process::ExitCode;
use xtask::run_cli;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Ok(start_directory) = std::env::current_dir() else {
        eprintln!("guard failed: cannot read the current directory");
        return ExitCode::from(xtask::cli::EXIT_FAILURE);
    };
    ExitCode::from(run_cli(&args, &start_directory, &mut std::io::stderr()))
}
