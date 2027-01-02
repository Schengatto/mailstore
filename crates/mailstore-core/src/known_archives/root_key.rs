use std::path::Path;

pub(super) fn root_key(root: &Path) -> String {
    fold_case(&root.to_string_lossy())
}

#[cfg(any(windows, target_os = "macos"))]
fn fold_case(text: &str) -> String {
    text.to_lowercase()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn fold_case(text: &str) -> String {
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn roots_that_differ_only_in_case_share_a_key() {
        let upper = root_key(Path::new("/Users/Mail/Archive"));
        let lower = root_key(Path::new("/users/mail/archive"));
        assert_eq!(upper, lower);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn roots_that_differ_only_in_case_stay_distinct() {
        let upper = root_key(Path::new("/Users/Mail/Archive"));
        let lower = root_key(Path::new("/users/mail/archive"));
        assert_ne!(upper, lower);
    }

    #[test]
    fn different_roots_have_different_keys() {
        assert_ne!(root_key(Path::new("/a/one")), root_key(Path::new("/a/two")));
    }
}
