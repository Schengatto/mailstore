use crate::guard_error::GuardError;
use crate::thresholds::{CLIPPY_NESTING_OFFSET, Thresholds};
use std::path::PathBuf;

pub(crate) const ESLINT_CONFIG: &str = "app/ui/eslint.clean-code.json";

pub fn check_clippy_config(text: &str, thresholds: &Thresholds) -> Vec<String> {
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(error) => return vec![format!("invalid TOML: {error}")],
    };
    let expected = [
        ("too-many-lines-threshold", thresholds.function_lines),
        ("cognitive-complexity-threshold", thresholds.complexity),
        (
            "excessive-nesting-threshold",
            thresholds.nesting + CLIPPY_NESTING_OFFSET,
        ),
        ("too-many-arguments-threshold", thresholds.parameters),
    ];
    mismatches(&expected, |key| table.get(key)?.as_integer())
}

pub fn check_eslint_config(text: &str, thresholds: &Thresholds) -> Result<Vec<String>, GuardError> {
    let config: serde_json::Value =
        serde_json::from_str(text).map_err(|source| GuardError::Json {
            path: PathBuf::from(ESLINT_CONFIG),
            source,
        })?;
    let expected = [
        ("maxLines", thresholds.file_lines),
        ("maxLinesPerFunction", thresholds.function_lines),
        ("complexity", thresholds.complexity),
        ("maxDepth", thresholds.nesting),
        ("maxParams", thresholds.parameters),
    ];
    Ok(mismatches(&expected, |key| config.get(key)?.as_i64()))
}

fn mismatches(
    expected: &[(&str, usize)],
    found_value: impl Fn(&str) -> Option<i64>,
) -> Vec<String> {
    expected
        .iter()
        .filter_map(|&(key, expected_value)| {
            let found = found_value(key);
            let found_as_size = found.and_then(|value| usize::try_from(value).ok());
            (found_as_size != Some(expected_value)).then(|| {
                let found_text = found.map_or("missing".to_owned(), |value| value.to_string());
                format!("{key} expected {expected_value}, found {found_text}")
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thresholds::CLEAN_CODE;

    const MATCHING_CLIPPY: &str = "too-many-lines-threshold = 40\n\
        cognitive-complexity-threshold = 10\n\
        excessive-nesting-threshold = 5\n\
        too-many-arguments-threshold = 4\n";

    const MATCHING_ESLINT: &str = "{\"maxLines\":180,\"maxLinesPerFunction\":40,\"complexity\":10,\"maxDepth\":3,\"maxParams\":4}";

    #[test]
    fn accepts_matching_clippy_config() {
        assert!(check_clippy_config(MATCHING_CLIPPY, &CLEAN_CODE).is_empty());
    }

    #[test]
    fn reports_relaxed_clippy_threshold() {
        let text = MATCHING_CLIPPY.replace("= 40", "= 41");
        let messages = check_clippy_config(&text, &CLEAN_CODE);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains("too-many-lines-threshold"));
        assert!(messages[0].contains("40"));
        assert!(messages[0].contains("41"));
    }

    #[test]
    fn reports_missing_clippy_key() {
        let text = MATCHING_CLIPPY.replace("too-many-arguments-threshold = 4\n", "");
        let messages = check_clippy_config(&text, &CLEAN_CODE);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains("too-many-arguments-threshold"));
        assert!(messages[0].contains("missing"));
    }

    #[test]
    fn reports_invalid_clippy_toml() {
        assert_eq!(check_clippy_config("[", &CLEAN_CODE).len(), 1);
    }

    #[test]
    fn accepts_matching_eslint_config() {
        let messages = check_eslint_config(MATCHING_ESLINT, &CLEAN_CODE).unwrap();
        assert!(messages.is_empty());
    }

    #[test]
    fn reports_relaxed_eslint_threshold() {
        let text = MATCHING_ESLINT.replace("\"maxDepth\":3", "\"maxDepth\":4");
        let messages = check_eslint_config(&text, &CLEAN_CODE).unwrap();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains("maxDepth"));
    }

    #[test]
    fn rejects_invalid_eslint_json() {
        assert!(matches!(
            check_eslint_config("{", &CLEAN_CODE),
            Err(GuardError::Json { .. })
        ));
    }
}
