//! `init --github`: what the repository's files cannot enforce, asked of GitHub.

use std::path::Path;

use crate::error::{Error, Result};
use crate::init::Planted;
use crate::platform::gh::Gh;
use crate::platform::{Unapplied, Unreachable, policy};
use crate::{files, layout, platform};

/// How `--github` stopped short. Each is a different thing for a planter to do about it.
#[derive(Debug)]
pub enum GithubStop {
    /// It could not start: no `gh` on the search path, or no origin on github.com. Nothing of
    /// its own was written. [`crate::init::USAGE`].
    Unreachable(Unreachable),
    /// Its region of `.github/CODEOWNERS` could not be written. [`crate::init::FAILED`].
    Failed(Error),
    /// The ruleset was not applied: gh refused a call and said why, or the default branch's
    /// workflow reports no job the ruleset could require. [`crate::init::FAILED`].
    Unapplied(Unapplied),
    /// GitHub would block the gate, and the policy that lets it run was not created, so the
    /// ruleset requiring its check was left off. [`crate::init::FAILED`].
    Blocked(Unapplied),
}

/// `--github`, after the plain planting: the stem's region of `.github/CODEOWNERS`, then the
/// pull request gate read from the default branch, then on a public repository the policy
/// that lets that gate run, then the ruleset, which is applied only when the gate reports the
/// check it requires. Each change is a line in `planted`.
///
/// The origin and the `gh` to call arrive as arguments: `run` reads both from around the
/// process, and a test hands in a recorded `gh`.
pub fn github(
    root: &Path,
    origin: Option<&str>,
    gh: Option<&dyn Gh>,
    planted: &mut Planted,
) -> Option<GithubStop> {
    let (gh, repository) = match platform::reach(gh, origin) {
        Ok(reached) => reached,
        Err(why) => return Some(GithubStop::Unreachable(why)),
    };
    match write_codeowners(root, &repository.owner) {
        Ok(true) => planted.changed.push(layout::CODEOWNERS.to_owned()),
        Ok(false) => {}
        Err(error) => return Some(GithubStop::Failed(error)),
    }
    let about = match platform::about(gh, &repository) {
        Ok(about) => about,
        Err(unread) => return Some(GithubStop::Unapplied(unread)),
    };
    let gate = match platform::gate::read_gate(gh, &repository, &about.default_branch) {
        Ok(gate) => gate,
        Err(unread) => return Some(GithubStop::Unapplied(unread)),
    };
    if about.public && gate.reports(platform::REQUIRED_CHECK) {
        match policy::apply_policy(gh, &repository) {
            Ok(Some(line)) => planted.changed.push(line),
            Ok(None) => {}
            Err(unapplied) => return Some(GithubStop::Blocked(unapplied)),
        }
    }
    match platform::ruleset::apply_ruleset(gh, &repository, &gate) {
        Ok(Some(line)) => planted.changed.push(line),
        Ok(None) => {}
        Err(unapplied) => return Some(GithubStop::Unapplied(unapplied)),
    }
    None
}

/// The stem's region of `.github/CODEOWNERS` for `owner`, and every other line of that file
/// left alone. Whether the bytes moved.
fn write_codeowners(root: &Path, owner: &str) -> Result<bool> {
    let path = layout::codeowners(root);
    let existing = files::read_if_present(&path)?.unwrap_or_default();
    let planted = platform::codeowners::codeowners_in(
        &existing,
        &platform::codeowners::codeowners_region(owner),
    )?;
    files::write_if_changed(&path, planted.as_bytes())
}
