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

#[cfg(windows)]
impl TempTree {
    pub fn link_directory(&self, link_relative_path: &str, target_relative_path: &str) -> bool {
        let link = self.root.join(link_relative_path);
        let target = self.root.join(target_relative_path);
        std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link.components().collect::<PathBuf>())
            .arg(target.components().collect::<PathBuf>())
            .output()
            .is_ok_and(|output| output.status.success())
    }
}

#[cfg(unix)]
impl TempTree {
    pub fn link_directory(&self, link_relative_path: &str, target_relative_path: &str) -> bool {
        std::os::unix::fs::symlink(
            self.root.join(target_relative_path),
            self.root.join(link_relative_path),
        )
        .is_ok()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
