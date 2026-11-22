use std::fs;
use std::path::{Path, PathBuf};

pub struct TempTree {
    root: PathBuf,
}

impl TempTree {
    pub fn new(test_name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("xtask-{}-{test_name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn write(&self, relative_path: &str, content: &str) {
        let path = self.root.join(relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
