pub mod cli;
pub mod config_mirror;
pub mod file_system;
pub mod guard;
pub mod guard_config;
pub mod guard_error;
pub mod release_versions;
pub mod repository_root;
pub mod rust_source;
pub mod thresholds;
pub mod workspace_lints;
pub mod workspace_members;

pub use cli::run_cli;
pub use config_mirror::{check_clippy_config, check_eslint_config};
pub use guard::run_guard;
pub use guard_error::GuardError;
pub use rust_source::{code_line_count, comment_lines};
pub use thresholds::{CLEAN_CODE, CLIPPY_NESTING_OFFSET, Thresholds, Violation};
pub use workspace_lints::{declares_workspace_lints, workspace_lint_flags};

#[cfg(test)]
mod release_fixtures;
#[cfg(test)]
mod temp_tree;
