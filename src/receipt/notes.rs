//! Commits, and the git notes that carry their receipts.

use std::path::Path;

use crate::error::{Error, Result};
use crate::git;
use crate::plant::gitconfig;
use crate::receipt::attestation::canonical_url;

/// The full hash of a revision's commit, refusing anything that is not one.
pub fn commit_of(root: &Path, rev: &str) -> Result<String> {
    Ok(
        git::text(root, &["rev-parse", &format!("{rev}^{{commit}}")])?
            .trim()
            .to_owned(),
    )
}

/// The hash of the tree a commit points at.
pub fn tree_of(root: &Path, rev: &str) -> Result<String> {
    Ok(git::text(root, &["rev-parse", &format!("{rev}^{{tree}}")])?
        .trim()
        .to_owned())
}

/// The abbreviation git itself would print for a commit, so a line names it the way every
/// other tool in the repository does.
pub(super) fn short_of(root: &Path, commit: &str) -> Result<String> {
    Ok(git::text(root, &["rev-parse", "--short", commit])?
        .trim()
        .to_owned())
}

/// The commits `verify` was asked about, oldest first.
///
/// # Errors
///
/// [`Error::Git`] when git cannot resolve the revision or the range.
pub fn commits(root: &Path, rev: Option<&str>, range: Option<&str>) -> Result<Vec<String>> {
    if let Some(range) = range {
        return Ok(git::text(root, &["rev-list", "--reverse", range])?
            .lines()
            .map(str::to_owned)
            .collect());
    }
    let rev = rev.unwrap_or("HEAD");
    Ok(vec![commit_of(root, rev)?])
}

/// The note one commit carries on the receipts ref, or `None` when it carries none.
///
/// Read as the blob git holds rather than through `git notes show`, so what is hashed here
/// is what is stored, byte for byte.
///
/// # Errors
///
/// [`Error::Git`] when git could not be run or failed for a reason other than the absence of
/// a note; [`Error::Receipt`] when the note's bytes are not UTF-8.
pub fn read_note(root: &Path, commit: &str) -> Result<Option<String>> {
    let listing = ["notes", "--ref", gitconfig::RECEIPTS_REF, "list", commit];
    let listed = git::output(root, &listing)?;
    // git answers 1 for an object with no note, which is an answer and not a failure.
    if listed.status.code() == Some(1) {
        return Ok(None);
    }
    if !listed.status.success() {
        return Err(git::refused(root, &listing, &listed));
    }
    let blob = String::from_utf8_lossy(&listed.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    if blob.is_empty() {
        return Ok(None);
    }

    let reading = ["cat-file", "blob", blob.as_str()];
    let bytes = git::output(root, &reading)?;
    if !bytes.status.success() {
        return Err(git::refused(root, &reading, &bytes));
    }
    String::from_utf8(bytes.stdout)
        .map(Some)
        .map_err(|_| Error::Receipt {
            commit: commit.to_owned(),
            problem: "its note is not UTF-8, so it is not a receipt this stem wrote".to_owned(),
        })
}

/// Attach `text` to `commit` on the receipts ref, replacing any note already there.
///
/// The bytes go in on stdin (`-F -`), so sealing never writes a scratch file into somebody's
/// repository on its way to writing a note.
///
/// # Errors
///
/// [`Error::Git`] when git could not be run or refused the note.
pub fn write_note(root: &Path, commit: &str, text: &str) -> Result<()> {
    let args = [
        "notes",
        "--ref",
        gitconfig::RECEIPTS_REF,
        "add",
        "-f",
        "-F",
        "-",
        commit,
    ];
    git::text_from(root, &args, text).map(|_| ())
}

/// The url `origin` is at, or `None` when the repository has no such remote.
fn origin_url(root: &Path) -> Result<Option<String>> {
    let output = git::output(root, &["config", "--get", "remote.origin.url"])?;
    if !output.status.success() {
        return Ok(None);
    }
    let url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((!url.is_empty()).then_some(url))
}

/// The name the subject takes: the repository's canonical url.
///
/// # Errors
///
/// [`Error::Receipt`] when the repository has no `origin`. A receipt names the repository it
/// is about, and a repository nobody has pushed anywhere has no name to give that is not
/// this machine's own path, which the plan forbids a receipt to carry.
pub(super) fn subject_name(root: &Path, commit: &str) -> Result<String> {
    match origin_url(root)? {
        Some(url) => Ok(canonical_url(&url)),
        None => Err(Error::Receipt {
            commit: commit.to_owned(),
            problem: "this repository has no origin remote, so a receipt has no canonical name \
                      for its subject; give it one with `git remote add origin <url>`"
                .to_owned(),
        }),
    }
}
