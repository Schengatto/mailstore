use crate::guard_error::GuardError;
use std::fs;
use std::path::{Path, PathBuf};

const SKIPPED_RELATIVE_PATHS: [&str; 2] = ["xtask/fixtures", "app/src-tauri/gen"];

pub fn read_text(path: &Path) -> Result<String, GuardError> {
    fs::read_to_string(path).map_err(GuardError::io(path))
}

pub fn slash_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn child_directories(directory: &Path) -> Result<Vec<PathBuf>, GuardError> {
    let mut children = directory_entries(directory)?;
    children.retain(|child| is_real_directory(child));
    Ok(children)
}

pub fn rust_files_under(root: &Path, directory: &Path) -> Result<Vec<PathBuf>, GuardError> {
    let mut files = Vec::new();
    if directory.is_dir() {
        collect_rust_files(root, directory, &mut files)?;
    }
    Ok(files)
}

fn collect_rust_files(
    root: &Path,
    directory: &Path,
    files: &mut Vec<PathBuf>,
) -> Result<(), GuardError> {
    for entry in directory_entries(directory)? {
        if is_real_directory(&entry) {
            if !is_skipped_directory(root, &entry) {
                collect_rust_files(root, &entry, files)?;
            }
        } else if is_regular_file(&entry)
            && entry.extension().is_some_and(|extension| extension == "rs")
        {
            files.push(entry);
        }
    }
    Ok(())
}

fn is_real_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_dir())
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file())
}

fn is_skipped_directory(root: &Path, directory: &Path) -> bool {
    let name = directory.file_name().and_then(|name| name.to_str());
    match name {
        Some("node_modules") => true,
        Some("target") => directory
            .parent()
            .is_some_and(|parent| parent.join("Cargo.toml").is_file()),
        _ => SKIPPED_RELATIVE_PATHS.contains(&slash_path(root, directory).as_str()),
    }
}

fn directory_entries(directory: &Path) -> Result<Vec<PathBuf>, GuardError> {
    let mut entries = fs::read_dir(directory)
        .map_err(GuardError::io(directory))?
        .map(|entry| entry.map(|found| found.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(GuardError::io(directory))?;
    entries.sort();
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_tree::TempTree;

    #[test]
    fn normalises_separators_to_forward_slashes() {
        let root = Path::new("repo");
        let path = root.join("crates").join("a").join("lib.rs");
        assert_eq!(slash_path(root, &path), "crates/a/lib.rs");
    }

    #[test]
    fn replaces_backslashes_on_every_platform() {
        let path = Path::new("repo/crates\\a\\lib.rs");
        assert_eq!(slash_path(Path::new("repo"), path), "crates/a/lib.rs");
    }

    #[test]
    fn lists_rust_files_and_skips_ignored_directories() {
        let tree = TempTree::new("file-system-skip");
        tree.write("crates/a/Cargo.toml", "");
        tree.write("crates/a/src/lib.rs", "");
        tree.write("crates/a/target/debug/build.rs", "");
        tree.write("crates/a/node_modules/x/y.rs", "");
        tree.write("app/src-tauri/gen/schema.rs", "");
        tree.write("xtask/fixtures/f/src/lib.rs", "");
        tree.write("crates/a/readme.md", "");
        let found = rust_files_under(tree.root(), tree.root()).unwrap();
        let relative: Vec<String> = found
            .iter()
            .map(|file| slash_path(tree.root(), file))
            .collect();
        assert_eq!(relative, vec!["crates/a/src/lib.rs"]);
    }

    #[test]
    fn missing_directory_yields_no_files() {
        let tree = TempTree::new("file-system-missing");
        let found = rust_files_under(tree.root(), &tree.root().join("absent")).unwrap();
        assert!(found.is_empty());
    }

    #[test]
    fn lists_only_child_directories() {
        let tree = TempTree::new("file-system-children");
        tree.write("crates/a/Cargo.toml", "");
        tree.write("crates/notes.txt", "");
        let children = child_directories(&tree.root().join("crates")).unwrap();
        assert_eq!(children.len(), 1);
    }

    #[test]
    fn scans_source_modules_named_like_skipped_directories() {
        let tree = TempTree::new("file-system-named-target");
        tree.write("crates/a/Cargo.toml", "");
        tree.write("crates/a/src/target/mod.rs", "");
        tree.write("crates/a/src/gen/mod.rs", "");
        let found = rust_files_under(tree.root(), tree.root()).unwrap();
        let relative: Vec<String> = found
            .iter()
            .map(|file| slash_path(tree.root(), file))
            .collect();
        assert_eq!(
            relative,
            vec!["crates/a/src/gen/mod.rs", "crates/a/src/target/mod.rs"]
        );
    }

    #[test]
    fn does_not_follow_directory_links() {
        let tree = TempTree::new("file-system-links");
        tree.write("crates/a/src/lib.rs", "");
        if !tree.link_directory("crates/a/src/loop_back", "") {
            return;
        }
        let found = rust_files_under(tree.root(), tree.root()).unwrap();
        assert_eq!(found.len(), 1);
    }
}
