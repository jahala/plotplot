//! What verified a commit: the stamps it added to the map, and weeder's own answer.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::Result;
use crate::receipt::attestation::{Stamp, WEEDER, WeederResult};
use crate::receipt::drafting::Sha256Digest;
use crate::{files, git, layout, sarif};

/// Where the loops live, and so where a stamp can be added.
const LOOPS_DIR: &str = "docs/tend";

/// The suffix of a loop file, which is what tells one from a page beside it.
const LOOP_SUFFIX: &str = ".tend.html";

/// Every added line of a unified diff that stamps a check, with the file it was added to.
///
/// A stamp is a checklist line the diff adds that carries both `[x]` and an `@<sha>` token:
/// the box the verifier ticked and the evidence it ticked it on.
pub fn added_stamp_lines(diff: &str) -> Vec<(String, String)> {
    let mut file: Option<String> = None;
    let mut added = Vec::new();
    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            file = is_loop(path).then(|| path.to_owned());
            continue;
        }
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        let Some(content) = line.strip_prefix('+') else {
            continue;
        };
        let Some(path) = &file else { continue };
        if is_stamped(content) && stamp_sha(content).is_some() {
            added.push((path.clone(), content.to_owned()));
        }
    }
    added
}

/// Whether a path is one of the loop files a stamp can land in.
fn is_loop(path: &str) -> bool {
    path.starts_with(&format!("{LOOPS_DIR}/")) && path.ends_with(LOOP_SUFFIX)
}

/// Whether a line is a checklist line with its box ticked.
fn is_stamped(line: &str) -> bool {
    line.trim_start().starts_with("- [x]")
}

/// Whether a line is a checklist line at all, ticked or not.
fn is_check(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("- [x]") || line.starts_with("- [ ]")
}

/// The sha a stamp carries: the first `@<hex>` token on the line.
pub fn stamp_sha(line: &str) -> Option<&str> {
    line.split_whitespace().find_map(|token| {
        let sha = token.strip_prefix('@')?;
        let hex = (4..=40).contains(&sha.len()) && sha.chars().all(|c| c.is_ascii_hexdigit());
        hex.then_some(sha)
    })
}

/// The loop a file belongs to: the file name without its suffix.
pub fn loop_name(path: &str) -> Option<&str> {
    path.rsplit('/').next()?.strip_suffix(LOOP_SUFFIX)
}

/// Which check a stamped line is, counting checklist lines in the file it now sits in.
///
/// tend addresses a check by its position in the loop, which is what `tend verify
/// --check <n>` takes, so `<loop>:c<n>` is the same address the verifier was called with.
pub fn check_id(path: &str, line: &str, file: &str) -> Option<String> {
    let name = loop_name(path)?;
    let mut seen = 0;
    for candidate in file.lines() {
        if !is_check(candidate) {
            continue;
        }
        seen += 1;
        if candidate == line {
            return Some(format!("{name}:c{seen}"));
        }
    }
    None
}

/// The paths one commit changed.
pub(super) fn changed_files(root: &Path, commit: &str) -> Result<Vec<String>> {
    let text = git::text(
        root,
        &[
            "-c",
            "core.quotePath=false",
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            commit,
        ],
    )?;
    Ok(text.lines().map(str::to_owned).collect())
}

/// The stamps one commit's diff added to the loops.
pub(super) fn stamps(root: &Path, commit: &str) -> Result<Vec<Stamp>> {
    let diff = git::text(
        root,
        &[
            "-c",
            "core.quotePath=false",
            "diff-tree",
            "--no-commit-id",
            "-r",
            "-p",
            commit,
            "--",
            LOOPS_DIR,
        ],
    )?;

    let mut stamps = Vec::new();
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (path, line) in added_stamp_lines(&diff) {
        let file = match files.get(&path) {
            Some(file) => file,
            None => {
                let text = git::text(root, &["show", &format!("{commit}:{path}")])?;
                files.entry(path.clone()).or_insert(text)
            }
        };
        let (Some(check), Some(sha)) = (check_id(&path, &line, file), stamp_sha(&line)) else {
            continue;
        };
        stamps.push(Stamp {
            check,
            sha: sha.to_owned(),
        });
    }
    Ok(stamps)
}

/// What the pinned weeder says about this commit, when the repository has one to ask.
///
/// A judge that is not fetched is not a finding, and a judge that answers with something
/// other than SARIF is not a count: both leave the block `null` and the second says why on
/// the caller's stderr.
pub(super) fn weeder_verification(
    root: &Path,
    commit: &str,
) -> (Option<WeederResult>, Option<String>) {
    let program = layout::judge_binary(root, WEEDER);
    if !program.exists() {
        return (None, None);
    }

    let output = Command::new(&program)
        .args([
            "check",
            "--format",
            "sarif",
            "--base",
            &format!("{commit}^"),
        ])
        .current_dir(root)
        .stdin(Stdio::null())
        .output();
    let output = match output {
        Ok(output) => output,
        Err(source) => {
            return (
                None,
                Some(format!("{} could not be run: {source}", program.display())),
            );
        }
    };

    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    match sarif::validate_from(WEEDER, &printed) {
        Ok(log) => (
            Some(WeederResult {
                sarif: Sha256Digest {
                    sha256: files::sha256(printed.as_bytes()),
                },
                block: sarif::block_count(&log),
                warn: sarif::level_count(&log, sarif::WARNING_LEVEL),
            }),
            None,
        ),
        Err(problem) => (
            None,
            Some(format!(
                "the receipt for {commit} carries no weeder result: {problem}"
            )),
        ),
    }
}
