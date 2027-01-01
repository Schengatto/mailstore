use std::fs::File;
use std::io::{self, Read};

pub(crate) fn read_capped(file: File, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let expected = file.metadata()?.len();
    if expected > limit {
        return Ok(None);
    }
    let capacity = usize::try_from(expected).unwrap_or(0).saturating_add(1);
    let mut bytes = Vec::with_capacity(capacity);
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    let within_limit = u64::try_from(bytes.len()).is_ok_and(|length| length <= limit);
    Ok(within_limit.then_some(bytes))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn file_with(content: &[u8]) -> File {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(content).unwrap();
        file.reopen().unwrap()
    }

    #[test]
    fn content_up_to_the_limit_is_returned() {
        let read = read_capped(file_with(b"four"), 4).unwrap();
        assert_eq!(read.as_deref(), Some(b"four".as_slice()));
    }

    #[test]
    fn content_over_the_limit_is_refused() {
        assert_eq!(read_capped(file_with(b"five!"), 4).unwrap(), None);
    }
}
