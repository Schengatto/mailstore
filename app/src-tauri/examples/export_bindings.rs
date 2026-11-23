use std::process::ExitCode;

fn main() -> ExitCode {
    match mailstore_app_lib::ipc::export_bindings() {
        Ok(path) => {
            println!("wrote {}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("could not export the IPC bindings: {error}");
            ExitCode::FAILURE
        }
    }
}
