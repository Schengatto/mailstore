use mailstore_store::{Catalog, MessageDigest};

use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;

pub(crate) fn remove_blobs(
    access: &ArchiveAccess<'_>,
    catalog: &Catalog<'_>,
    digests: &[MessageDigest],
) -> Result<u64, CoreError> {
    let blobs = access.blobs();
    let mut tombstones = catalog.tombstones();
    for digest in digests {
        blobs.delete(digest, &mut tombstones)?;
    }
    Ok(digests.len() as u64)
}
