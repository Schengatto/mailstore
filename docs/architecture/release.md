# Release pipeline

How a merged change becomes a published installer. One repo-wide version covers the Rust
workspace, the root `package.json` and `app/ui/package.json`. release-please owns the version
and the changelog; nothing is bumped by hand. Where this text and the workflows disagree, the
workflows are the source of truth; report the difference.

## Files

| File | Role |
|---|---|
| `release-please-config.json` | One root package of type `node`. Extra files: `Cargo.toml` (`workspace.package.version`), every path-only package in `Cargo.lock`, `app/ui/package.json`. Releases are drafts and the tag is created with the release. |
| `.release-please-manifest.json` | The current released version, key `"."`. |
| `.github/workflows/release-please.yml` | Runs after CI succeeds on a push to `main`. Opens or updates the release PR, dispatches CI on it, dispatches `release.yml` on a new tag. |
| `.github/workflows/release.yml` | Builds the installers from the tag and attaches them to the draft release. |
| `xtask/src/release_versions.rs` | The guard that fails when the version files disagree. |

## Flow

1. A `feat` or `fix` change merges into `main`.
2. CI runs on `main`. When it succeeds, `release-please.yml` runs.
3. release-please opens or updates the release PR with the version bump and `CHANGELOG.md`.
   `release-please.yml` dispatches CI on the release branch with `gh workflow run ci.yml`.
4. When that CI is green, merge the release PR with
   `gh pr merge <number> --merge --match-head-commit <sha>`.
5. CI runs on `main` for the merge commit. On success `release-please.yml` runs again, creates
   the tag `vX.Y.Z` and a draft GitHub release, then dispatches `release.yml` on the tag.
6. `release.yml` requires a successful CI run on the tagged commit, builds the NSIS installer,
   checks that the installer name, the executable `ProductVersion` and the tag all match the
   manifest version, and uploads the artifact.
7. The `publish` job attaches the installer to the draft release.
8. Publish the draft release by hand.

On pull requests that touch the release files, `release.yml` builds the installer as a
workflow artifact only. The CI-on-tag check and `publish` run only on `v*` tags.

If CI fails on the tagged commit (for example a flake), `release.yml` refuses the tag. Re-run
the failed push run of CI on that commit with `gh run rerun <run-id> --failed` (dispatching
`ci.yml` on `main` would test the current HEAD, not the tagged commit), then re-run
`release.yml` on the tag with `gh workflow run release.yml --ref vX.Y.Z`.

## Why `workflow_run` and no PAT

Events created with `GITHUB_TOKEN` do not start other workflows, except `workflow_dispatch`.
A release PR opened by release-please therefore gets no CI on its own, and a tag it creates
starts nothing. The workflow dispatches `ci.yml` and `release.yml` explicitly, which needs
only `actions: write`, so no personal access token is stored. `workflow_run` on `CI` makes
release-please act only on a commit that already passed CI.

One-off repository setting, so release-please can open pull requests:

```
gh api -X PUT repos/Schengatto/mailstore/actions/permissions/workflow -f default_workflow_permissions=read -F can_approve_pull_request_reviews=true
```

## Runners

Every job runs on self-hosted runners with the label `mailstore`, because GitHub-hosted
runners are unavailable on this account. Both runners live on the developer PC and run as the
developer's user.

| Runner | Labels | Location | Start |
|---|---|---|---|
| Windows | `self-hosted, Windows, X64, mailstore` | `C:\Users\schin\actions-runner\mailstore-win` | Scheduled task `GitHubRunner-mailstore-win` at logon; `start-runner.cmd` puts PowerShell 7 (`C:\Users\schin\tools\pwsh7`) and `gh` on `PATH` |
| Linux | `self-hosted, Linux, X64, mailstore` | WSL `Ubuntu-22.04`, `/opt/actions-runner`, user root | Scheduled task `GitHubRunner-mailstore-linux` at logon |

The Linux runner needs the Tauri system packages (`libwebkit2gtk-4.1-dev`,
`libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`, `build-essential`, `libssl-dev`),
`gh`, `jq` and `rustup`. The jobs install Rust, Node and pnpm themselves.

The runners share `~/.cargo` and `~/.rustup` with the developer's user, so the Rust setup step
uses `cache-bin: false`: with the default, the rust-cache cleanup deletes `rustup`, `cargo` and
`rustc` from `~/.cargo/bin` at the end of every job. On Windows the jobs set the rustup default
host to `x86_64-pc-windows-msvc`: a rustup installed from Git Bash defaults to the GNU host,
which fails to compile `getrandom` without `dlltool.exe`.

The CI matrix has no macOS job, so the iOS target check does not run. To go back to
GitHub-hosted runners, restore `windows-latest`, `ubuntu-22.04` and `macos-latest` in the
`runs-on` lines of the three workflows.

Self-hosted runners execute workflow code from every branch with the user's rights, and the
repository is public. Three safeguards keep fork code off them:

- The repository requires maintainer approval before workflows run for any outside
  contributor (`approval_policy=all_external_contributors`):

  ```
  gh api -X PUT repos/Schengatto/mailstore/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors
  ```

- In `ci.yml`, jobs of a pull request from a fork run on GitHub-hosted runners
  (`matrix.hosted`), never on the self-hosted ones.
- The `windows` job of `release.yml` skips pull requests from forks.

A fork pull request can edit the workflows themselves, so the approval is the real gate:
before approving a run, read every change under `.github/`.

## Versioning

- `feat` bumps the minor version, `fix` bumps the patch version.
- A breaking change (`!` or a `BREAKING CHANGE` footer) bumps the minor version while the
  version is 0.x (`bump-minor-pre-major`).
- Other types (`docs`, `build`, `ci`, `test`, `refactor`) do not create a release.

## Version guard

`cargo guard` compares the manifest version with `Cargo.toml`, `package.json`,
`app/ui/package.json` and every workspace crate in `Cargo.lock`. Any difference is a
violation, so a hand edit of one file fails CI.

## Add a platform

M2 (Linux) and M3 (iOS) add a sibling job to `release.yml` next to `windows`. The job builds
its artifact, checks the version the same way and uploads it with `actions/upload-artifact`.
Add the job to the `needs` list of `publish` and a download step for its artifact, then attach
the file in the same `gh release upload` call.
