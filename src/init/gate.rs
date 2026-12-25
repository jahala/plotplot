//! The pull request gate `init` plants: the workflow, and weeder's hold on it.

use std::path::Path;

use crate::error::Result;
use crate::init::Planted;
use crate::plant::weeder_toml;
use crate::{files, layout, platform};

/// The last line of the gate `init` writes. The steps below it are the repository's own, in
/// the same required job, and a second planting keeps them.
pub const WORKFLOW_END: &str = "      # plotplot:end\n";

/// The pull request gate `init` writes.
///
/// Hosted runners only: a runner registered on a public repository lets a pull request from
/// a fork run its own code on that machine (jahala/plotplot issue 7).
pub fn workflow(own_stem: bool) -> String {
    // The stem is always installed from the umbrella, never built from the pull request's
    // checkout, and in the runner's temporary directory, so no file the pull request carries
    // (a rust-toolchain.toml can name a toolchain on disk) chooses what builds it. The
    // umbrella's own gate takes the stem its base branch holds; every other repository takes
    // the umbrella's default branch, which a hosted runner reaches while the umbrella is
    // public.
    let repository = env!("CARGO_PKG_REPOSITORY");
    let plant = if own_stem {
        [
            "      - name: plant the stem".to_owned(),
            "        # This repository is the stem's own, so the gate builds the stem its base branch".to_owned(),
            "        # holds, never the pull request's.".to_owned(),
            "        working-directory: ${{ runner.temp }}".to_owned(),
            "        env:".to_owned(),
            "          BASE_SHA: ${{ github.event.pull_request.base.sha }}".to_owned(),
            format!("        run: cargo install --locked --git {repository} --rev \"$BASE_SHA\" plotplot"),
        ]
        .join("\n")
    } else {
        [
            "      - name: plant the stem".to_owned(),
            "        # plotplot has no release yet, so this builds it from the umbrella's default".to_owned(),
            "        # branch, which a hosted runner reaches only while the umbrella is public. Name".to_owned(),
            "        # a tag here once a season is tagged.".to_owned(),
            "        working-directory: ${{ runner.temp }}".to_owned(),
            format!("        run: cargo install --locked --git {repository} plotplot"),
        ]
        .join("\n")
    };
    format!(
        "\
# Written by plotplot init: the gate every pull request passes.
#
# Runs on pull_request_target, so the workflow that judges a pull request is the base
# branch's copy of this file, and a pull request that edits it is judged by the gate it
# edits. Nothing the pull request carries is executed: its tree is checked out as data, the
# stem comes from the umbrella, and the judges come from the base branch's garden.lock. The
# first pull request that brings this file cannot run it, because the base branch does not
# have it yet; that one is merged by the repository's operator after review.
#
# Steps below the plotplot:end line at the bottom are this repository's own: they run in the
# same required job, and plotplot init keeps them when it writes this file again.
#
# Runs on GitHub's hosted runners and nothing else. A runner of your own, registered on a
# public repository, lets a pull request from a fork run its own code on that machine
# (jahala/plotplot issue 7).

name: plotplot check

on:
  pull_request_target:

permissions:
  contents: read

jobs:
  # The ruleset plotplot applies on the default branch requires a check called {check}.
  # Rename this job and the branch is silently unprotected; change the steps freely.
  {check}:
    name: {check}
    runs-on: ubuntu-latest
    timeout-minutes: 15
    steps:
      # The pull request's merge commit, as data only, with no credential left behind.
      - uses: actions/checkout@v5
        with:
          ref: refs/pull/${{{{ github.event.pull_request.number }}}}/merge
          # A gate that judges a diff needs the base of the pull request, not one commit.
          fetch-depth: 0
          persist-credentials: false
          # GitHub turns a fork's pull request away on this trigger unless a workflow says it
          # knows the risk. The risk is running what the fork wrote, and no step here does: the
          # tree is only read. Keep the steps you add that way.
          allow-unsafe-pr-checkout: true

{plant}

      - name: the pull request's range
        id: range
        # The tree against the commit where the pull request left its base branch. The merge
        # base rather than the base branch's tip, because a tip that moved on since would put
        # its own new commits, reversed, into the range.
        env:
          BASE_SHA: ${{{{ github.event.pull_request.base.sha }}}}
        run: |
          base=\"$(git merge-base \"$BASE_SHA\" HEAD)\"
          echo \"base=$base\" >> \"$GITHUB_OUTPUT\"

      - name: resolve the judges the base pins
        # Over a range, every judge is the one the base's garden.lock pins.
        env:
          BASE: ${{{{ steps.range.outputs.base }}}}
        run: plotplot lock verify --base \"$BASE\"

      - name: plotplot check --strict
        env:
          BASE: ${{{{ steps.range.outputs.base }}}}
        run: plotplot check --strict --base \"$BASE\"

{WORKFLOW_END}",
        check = platform::REQUIRED_CHECK,
    )
}

/// Whether the repository at `root` is the stem's own: a `Cargo.toml` at the root whose
/// package is `plotplot`.
///
/// # Errors
///
/// [`crate::error::Error::Io`] when a `Cargo.toml` is there and cannot be read; a manifest that is not
/// TOML, or names another package, is simply not the stem's.
pub fn is_stems_own(root: &Path) -> Result<bool> {
    let path = root.join("Cargo.toml");
    let Some(text) = files::read_if_present(&path)? else {
        return Ok(false);
    };
    let Ok(manifest) = text.parse::<toml::Table>() else {
        return Ok(false);
    };
    Ok(manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(|name| name.as_str())
        == Some(env!("CARGO_PKG_NAME")))
}

/// The pull request gate held at weeder's constitution tier, in the stem's region of
/// `weeder.toml`, and every other line of that file left alone.
pub(super) fn write_weeder_guardrails(root: &Path, planted: &mut Planted) -> Result<()> {
    let path = root.join(layout::WEEDER_TOML);
    let existing = files::read_if_present(&path)?.unwrap_or_default();
    if let Some(text) = weeder_toml::planted(&existing, layout::WORKFLOW)?
        && files::write_if_changed(&path, text.as_bytes())?
    {
        planted.changed.push(layout::WEEDER_TOML.to_owned());
    }
    Ok(())
}

/// The gate every pull request passes, and every step the repository keeps below its end
/// marker left as it is.
pub(super) fn write_workflow(root: &Path, own_stem: bool, planted: &mut Planted) -> Result<()> {
    let path = root.join(layout::WORKFLOW);
    let existing = files::read_if_present(&path)?.unwrap_or_default();
    let own_steps = existing
        .split_once(WORKFLOW_END)
        .map_or("", |(_, below)| below);
    let text = format!("{}{own_steps}", workflow(own_stem));
    if files::write_if_changed(&path, text.as_bytes())? {
        planted.changed.push(layout::WORKFLOW.to_owned());
    }
    Ok(())
}
