#[cfg(test)]
mod support;

use std::path::{Path, PathBuf};

use mailstore_core::{CoreError, KnownArchives};
use mailstore_store::StoreError;
use support::pinning::{
    create_encrypted_in, is_blocked, open_plaintext_in, swap_header_for_plaintext,
};
use tempfile::TempDir;

#[cfg(test)]
struct PinnedArchive {
    _data: TempDir,
    parent: TempDir,
    known: KnownArchives,
}

#[cfg(test)]
impl PinnedArchive {
    fn new(folder: &str) -> Self {
        let (data, parent) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let known = KnownArchives::in_directory(data.path());
        let root = parent.path().join(folder);
        std::fs::create_dir(&root).unwrap();
        create_encrypted_in(&root, &known);
        swap_header_for_plaintext(&root);
        Self {
            _data: data,
            parent,
            known,
        }
    }

    fn root(&self, folder: &str) -> PathBuf {
        self.parent.path().join(folder)
    }

    fn is_blocked_at(&self, path: &Path) -> bool {
        is_blocked(open_plaintext_in(path, &self.known))
    }
}

#[cfg(windows)]
#[cfg(test)]
fn link_directory(link: &Path, target: &Path) -> bool {
    std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(unix)]
#[cfg(test)]
fn link_directory(link: &Path, target: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(not(any(windows, unix)))]
#[cfg(test)]
fn link_directory(_link: &Path, _target: &Path) -> bool {
    false
}

#[test]
fn a_trailing_separator_names_the_same_root() {
    let archive = PinnedArchive::new("mail");
    let spelled = format!(
        "{}{}",
        archive.root("mail").display(),
        std::path::MAIN_SEPARATOR
    );

    assert!(archive.is_blocked_at(Path::new(&spelled)));
}

#[test]
fn a_parent_segment_names_the_same_root() {
    let archive = PinnedArchive::new("mail");
    std::fs::create_dir(archive.root("other")).unwrap();
    let spelled = archive.root("other").join("..").join("mail");

    assert!(archive.is_blocked_at(&spelled));
}

#[test]
fn a_link_to_the_root_names_the_same_root() {
    let archive = PinnedArchive::new("mail");
    let link = archive.root("link");
    if !link_directory(&link, &archive.root("mail")) {
        eprintln!("skipped: directory links cannot be created here");
        return;
    }

    assert!(archive.is_blocked_at(&link));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_case_only_rename_of_the_folder_keeps_the_pin() {
    let archive = PinnedArchive::new("Mail");
    std::fs::rename(archive.root("Mail"), archive.root("mail-tmp")).unwrap();
    std::fs::rename(archive.root("mail-tmp"), archive.root("MAIL")).unwrap();

    assert!(archive.is_blocked_at(&archive.root("MAIL")));
    assert!(archive.is_blocked_at(&archive.root("mail")));
}

#[test]
fn renaming_the_folder_with_a_fresh_plaintext_header_is_not_protected() {
    let archive = PinnedArchive::new("mail");
    std::fs::rename(archive.root("mail"), archive.root("moved")).unwrap();

    let outcome = open_plaintext_in(&archive.root("moved"), &archive.known);

    assert!(matches!(
        outcome.map(drop),
        Err(CoreError::Store(StoreError::CatalogKeyRejected))
    ));
}
