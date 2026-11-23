use std::io;
use std::path::Path;

#[cfg(unix)]
pub(crate) fn sync_directory(directory: &Path) -> io::Result<()> {
    std::fs::File::open(directory)?.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn sync_directory(_directory: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
pub(crate) fn sync_published_entry(published: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(published)?
        .sync_all()
}

#[cfg(not(windows))]
pub(crate) fn sync_published_entry(_published: &Path) -> io::Result<()> {
    Ok(())
}
