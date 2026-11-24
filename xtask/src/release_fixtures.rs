use crate::release_versions::RELEASE_MANIFEST;
use crate::temp_tree::TempTree;

pub(crate) struct Versions {
    pub(crate) cargo_workspace: &'static str,
    pub(crate) root_package: &'static str,
    pub(crate) ui_package: &'static str,
    pub(crate) xtask_lock: &'static str,
}

pub(crate) const ALIGNED: Versions = Versions {
    cargo_workspace: "0.3.0",
    root_package: "0.3.0",
    ui_package: "0.3.0",
    xtask_lock: "0.3.0",
};

pub(crate) fn write_aligned_release_files(tree: &TempTree) {
    write_release_files(tree, &ALIGNED);
}

pub(crate) fn write_release_files(tree: &TempTree, versions: &Versions) {
    tree.write(RELEASE_MANIFEST, "{ \".\": \"0.3.0\" }");
    tree.write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"{}\"\n",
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
}
