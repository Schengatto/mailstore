use crate::guard_config::GUARD_CONFIG;
use std::path::{Path, PathBuf};

pub fn find_repository_root(start_directory: &Path) -> Option<PathBuf> {
    start_directory
        .ancestors()
        .find(|directory| directory.join(GUARD_CONFIG).is_file())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_tree::TempTree;

    #[test]
    fn finds_root_from_nested_directory() {
        let tree = TempTree::new("root-nested");
        tree.write(GUARD_CONFIG, "{}");
        tree.write("crates/a/src/lib.rs", "");
        let found = find_repository_root(&tree.root().join("crates/a/src"));
        assert_eq!(found.as_deref(), Some(tree.root()));
    }

    #[test]
    fn finds_root_from_root_itself() {
        let tree = TempTree::new("root-self");
        tree.write(GUARD_CONFIG, "{}");
        assert_eq!(
            find_repository_root(tree.root()).as_deref(),
            Some(tree.root())
        );
    }

    #[test]
    fn yields_nothing_without_guard_config() {
        let tree = TempTree::new("root-missing");
        tree.write("crates/a/src/lib.rs", "");
        let found = find_repository_root(&tree.root().join("crates/a"));
        assert!(found.is_none_or(|root| !root.starts_with(tree.root())));
    }
}
