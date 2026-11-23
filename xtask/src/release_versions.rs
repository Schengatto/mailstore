use crate::file_system::read_text;
use crate::guard_error::GuardError;
use crate::thresholds::Violation;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const RELEASE_MANIFEST: &str = ".release-please-manifest.json";
const CARGO_MANIFEST: &str = "Cargo.toml";
const CARGO_LOCK: &str = "Cargo.lock";
const PACKAGE_JSON_FILES: [&str; 2] = ["package.json", "app/ui/package.json"];

pub fn release_version_violations(root: &Path) -> Result<Vec<Violation>, GuardError> {
    let expected = expected_version(root)?;
    let mut violations = Vec::new();
    violations.extend(drift_violation(
        CARGO_MANIFEST,
        &cargo_workspace_version(root)?,
        &expected,
    ));
    for file in PACKAGE_JSON_FILES {
        violations.extend(drift_violation(
            file,
            &json_string(&root.join(file), "version")?,
            &expected,
        ));
    }
    violations.extend(lock_violations(root, &expected)?);
    Ok(violations)
}

fn expected_version(root: &Path) -> Result<String, GuardError> {
    json_string(&root.join(RELEASE_MANIFEST), ".")
}

fn json_string(path: &Path, key: &str) -> Result<String, GuardError> {
    let json: Value =
        serde_json::from_str(&read_text(path)?).map_err(|source| GuardError::Json {
            path: path.to_path_buf(),
            source,
        })?;
    json.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| missing_key(path, key))
}

fn cargo_workspace_version(root: &Path) -> Result<String, GuardError> {
    let path = root.join(CARGO_MANIFEST);
    let manifest = parse_toml(&path)?;
    manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("package")?.get("version")?.as_str())
        .map(str::to_owned)
        .ok_or_else(|| missing_key(&path, "workspace.package.version"))
}

fn lock_violations(root: &Path, expected: &str) -> Result<Vec<Violation>, GuardError> {
    let path = root.join(CARGO_LOCK);
    let lock = parse_toml(&path)?;
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| missing_key(&path, "package"))?;
    let mut violations = Vec::new();
    for package in packages
        .iter()
        .filter(|package| package.get("source").is_none())
    {
        let name = lock_field(package, &path, "name")?;
        let version = lock_field(package, &path, "version")?;
        if version != expected {
            violations.push(Violation {
                path: PathBuf::from(CARGO_LOCK),
                line: None,
                message: format!(
                    "crate {name} version {version} differs from release manifest {expected}"
                ),
            });
        }
    }
    Ok(violations)
}

fn lock_field<'a>(
    package: &'a toml::Value,
    path: &Path,
    field: &str,
) -> Result<&'a str, GuardError> {
    package
        .get(field)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| missing_key(path, &format!("package.{field}")))
}

fn parse_toml(path: &Path) -> Result<toml::Table, GuardError> {
    read_text(path)?.parse().map_err(|source| GuardError::Toml {
        path: path.to_path_buf(),
        source,
    })
}

fn missing_key(path: &Path, key: &str) -> GuardError {
    GuardError::MissingKey {
        path: path.to_path_buf(),
        key: key.to_owned(),
    }
}

fn drift_violation(file: &str, found: &str, expected: &str) -> Option<Violation> {
    (found != expected).then(|| Violation {
        path: PathBuf::from(file),
        line: None,
        message: format!("version {found} differs from release manifest {expected}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_tree::TempTree;

    struct Versions {
        cargo_workspace: &'static str,
        root_package: &'static str,
        ui_package: &'static str,
        xtask_lock: &'static str,
    }

    const ALIGNED: Versions = Versions {
        cargo_workspace: "0.3.0",
        root_package: "0.3.0",
        ui_package: "0.3.0",
        xtask_lock: "0.3.0",
    };

    fn write_tree(name: &str, versions: &Versions) -> TempTree {
        let tree = TempTree::new(name);
        tree.write(RELEASE_MANIFEST, "{ \".\": \"0.3.0\" }");
        tree.write(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"{}\"\n",
                versions.cargo_workspace
            ),
        );
        tree.write(
            "package.json",
            &format!("{{ \"version\": \"{}\" }}", versions.root_package),
        );
        tree.write(
            "app/ui/package.json",
            &format!("{{ \"version\": \"{}\" }}", versions.ui_package),
        );
        tree.write(
            "Cargo.lock",
            &format!(
                "version = 4\n\n\
                 [[package]]\nname = \"mailstore-core\"\nversion = \"0.3.0\"\n\n\
                 [[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n\
                 source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
                 [[package]]\nname = \"xtask\"\nversion = \"{}\"\n",
                versions.xtask_lock
            ),
        );
        tree
    }

    #[test]
    fn accepts_aligned_versions() {
        let tree = write_tree("release-aligned", &ALIGNED);
        assert!(release_version_violations(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn reports_cargo_workspace_drift() {
        let tree = write_tree(
            "release-cargo-drift",
            &Versions {
                cargo_workspace: "0.2.9",
                ..ALIGNED
            },
        );
        let violations = release_version_violations(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, PathBuf::from("Cargo.toml"));
        assert_eq!(
            violations[0].message,
            "version 0.2.9 differs from release manifest 0.3.0"
        );
    }

    #[test]
    fn reports_each_package_json_drift() {
        let tree = write_tree(
            "release-package-drift",
            &Versions {
                root_package: "0.2.9",
                ui_package: "0.4.0",
                ..ALIGNED
            },
        );
        let violations = release_version_violations(tree.root()).unwrap();
        let paths: Vec<_> = violations
            .iter()
            .map(|violation| violation.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("package.json"),
                PathBuf::from("app/ui/package.json")
            ]
        );
    }

    #[test]
    fn checks_every_unsourced_lock_entry() {
        let tree = write_tree(
            "release-lock-drift",
            &Versions {
                xtask_lock: "0.2.9",
                ..ALIGNED
            },
        );
        let violations = release_version_violations(tree.root()).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, PathBuf::from("Cargo.lock"));
        assert_eq!(
            violations[0].message,
            "crate xtask version 0.2.9 differs from release manifest 0.3.0"
        );
    }

    #[test]
    fn ignores_registry_lock_entries() {
        let tree = write_tree("release-registry", &ALIGNED);
        let lock = read_text(&tree.root().join("Cargo.lock")).unwrap();
        assert!(lock.contains("name = \"serde\""));
        assert!(release_version_violations(tree.root()).unwrap().is_empty());
    }

    #[test]
    fn rejects_release_manifest_without_root_entry() {
        let tree = write_tree("release-no-root", &ALIGNED);
        tree.write(RELEASE_MANIFEST, "{}");
        assert!(matches!(
            release_version_violations(tree.root()),
            Err(GuardError::MissingKey { .. })
        ));
    }
}
