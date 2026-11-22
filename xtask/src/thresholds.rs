use std::fmt;
use std::path::PathBuf;

pub struct Thresholds {
    pub file_lines: usize,
    pub function_lines: usize,
    pub complexity: usize,
    pub nesting: usize,
    pub parameters: usize,
}

pub const CLEAN_CODE: Thresholds = Thresholds {
    file_lines: 180,
    function_lines: 40,
    complexity: 10,
    nesting: 3,
    parameters: 4,
};

pub const CLIPPY_NESTING_OFFSET: usize = 2;

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match self.line {
            Some(line) => write!(formatter, "{path}:{line}: {}", self.message),
            None => write!(formatter, "{path}: {}", self.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_violation_with_line() {
        let violation = Violation {
            path: PathBuf::from("crates/a/src/lib.rs"),
            line: Some(3),
            message: "comment".to_owned(),
        };
        assert_eq!(violation.to_string(), "crates/a/src/lib.rs:3: comment");
    }

    #[test]
    fn displays_violation_without_line() {
        let violation = Violation {
            path: PathBuf::from("clippy.toml"),
            line: None,
            message: "mismatch".to_owned(),
        };
        assert_eq!(violation.to_string(), "clippy.toml: mismatch");
    }
}
