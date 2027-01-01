use super::*;

#[cfg(test)]
#[cfg(windows)]
fn link_directory(target: &Path, link: &Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(windows)]
fn link_file(target: &Path, link: &Path) -> bool {
    std::os::windows::fs::symlink_file(target, link).is_ok()
}

#[cfg(unix)]
fn link_file(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

fn is_refused(path: &Path) -> bool {
    matches!(open_source_file(path), Err(LegacyError::UnexpectedEntry))
}

#[test]
fn opening_a_directory_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    assert!(is_refused(folder.path()));
}

#[cfg(windows)]
#[test]
fn opening_a_junction_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("target");
    let link = folder.path().join("link");
    fs::create_dir(&target).unwrap();
    link_directory(&target, &link);
    assert!(is_refused(&link));
}

#[test]
fn opening_a_file_symlink_is_refused_or_skipped_without_symlink_privilege() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("target");
    let link = folder.path().join("link");
    fs::write(&target, b"content").unwrap();
    if !link_file(&target, &link) {
        let notice = "SKIPPED: no privilege to create a file symlink";
        io::Write::write_all(&mut io::stderr(), notice.as_bytes()).unwrap();
        return;
    }
    assert!(is_refused(&link));
}
