use std::io::{self, Write};
use std::path::Path;

use tempfile::{Builder, NamedTempFile};

pub(crate) fn stage_synced(
    root: &Path,
    prefix: &str,
    suffix: &str,
    bytes: &[u8],
) -> io::Result<NamedTempFile> {
    let mut staged = Builder::new()
        .prefix(prefix)
        .suffix(suffix)
        .tempfile_in(root)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    Ok(staged)
}

pub(crate) fn sync_published(root: &Path, published: &Path) -> io::Result<()> {
    sync_published_entry(published)?;
    sync_directory(root)
}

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
