use std::path::{Path, PathBuf};

use specta_typescript::Typescript;

use super::bindings_builder;

pub const BINDINGS_RELATIVE_PATH: &str = "../ui/src/bindings.ts";

#[derive(Debug, thiserror::Error)]
pub enum BindingsError {
    #[error("could not render the TypeScript bindings: {0}")]
    Render(#[from] specta_typescript::Error),
    #[error("could not read or write the TypeScript bindings: {0}")]
    Io(#[from] std::io::Error),
}

pub fn render_bindings() -> Result<String, BindingsError> {
    let scratch_directory = tempfile::tempdir()?;
    let scratch_file = scratch_directory.path().join("bindings.ts");
    bindings_builder().export(Typescript::default(), &scratch_file)?;
    Ok(std::fs::read_to_string(scratch_file)?)
}

pub fn bindings_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(BINDINGS_RELATIVE_PATH)
}

pub fn export_bindings() -> Result<PathBuf, BindingsError> {
    let path = bindings_path();
    std::fs::write(&path, render_bindings()?)?;
    Ok(path)
}
