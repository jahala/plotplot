//! The platform half of the law: what `init --github` projects onto GitHub, and what
//! `doctor --platform` reads back.
//!
//! The repository holds the truth in files, and the platform enforces it on people. A git
//! hook binds a person until `--no-verify`; only a ruleset binds past that (jahala/plotplot
//! issue 7). So `init --github` writes the stem's region of `.github/CODEOWNERS` and applies
//! one ruleset on the default branch, and `doctor --platform` asks GitHub which rules are in
//! force there, with read-only calls.
//!
//! The ruleset requires a check the pull request gate reports, so it is applied only once the
//! default branch's workflow reports it (jahala/plotplot issue 33): a ruleset requiring a check
//! no workflow on the branch reports lets no pull request merge, the one that would fix the
//! workflow included.
//!
//! GitHub is reached through `gh` behind [`gh::Gh`]. The body, the comparison, the region and the
//! read-back are pure functions over strings and JSON values with unit tests of their own;
//! `scripts/fit/stem.sh platform` runs the real binary against a recording `gh`.

pub mod codeowners;
pub mod gate;
pub mod gh;
pub mod policy;
pub mod readback;
pub mod ruleset;

use std::fmt;

use serde_json::Value;

use crate::error::one_line;
use crate::platform::gate::Gate;
use crate::platform::gh::{GH, Gh, call_line};
use crate::platform::ruleset::RULESET_NAME;
use crate::process::Ran;

/// The status check the ruleset requires, and the name of the pull request gate's job that
/// reports it (a contract ruled on 2026-09-10). The ruleset names the check, so a job renamed
/// without it silently unprotects the branch; the workflow, the body and the read-back all
/// read this one constant.
pub const REQUIRED_CHECK: &str = "garden";

/// A repository on github.com, as its origin url names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
}

impl Repository {
    /// `<owner>/<name>`, the way GitHub's paths spell it.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// The repository an origin url names on github.com, or `None` for any other host or shape.
///
/// Three spellings, each with or without `.git` and a trailing slash: https, ssh in scp form
/// (`git@github.com:`), and ssh as a url. Both segments go into an API path, so each has to be
/// a name GitHub itself accepts, and a url with anything after the name is not a repository.
pub fn github_repository(origin: &str) -> Option<Repository> {
    let rest = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| origin.trim().strip_prefix(prefix))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    if is_github_name(owner) && is_github_name(name) {
        Some(Repository {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    } else {
        None
    }
}

/// Letters, digits, `-`, `_` and `.`, and never a segment a path would read as a directory.
fn is_github_name(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Why the platform cannot be reached from here: each is one line a planter can act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreachable {
    /// No `gh` on the search path.
    NoGh,
    /// The repository has no `origin` remote.
    NoOrigin,
    /// `origin` is not a repository on github.com.
    NotGithub { origin: String },
}

impl fmt::Display for Unreachable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unreachable::NoGh => write!(out, "{GH} is not on PATH"),
            Unreachable::NoOrigin => out.write_str("this repository has no origin remote"),
            Unreachable::NotGithub { origin } => {
                write!(out, "origin {origin} is not a repository on github.com")
            }
        }
    }
}

/// The `gh` and the repository to act on, or why there are none.
///
/// `gh` is asked about first: without it nothing on the platform can be read or written,
/// whatever the origin says.
pub fn reach<G>(
    gh: Option<G>,
    origin: Option<&str>,
) -> std::result::Result<(G, Repository), Unreachable> {
    let gh = gh.ok_or(Unreachable::NoGh)?;
    let origin = origin.ok_or(Unreachable::NoOrigin)?;
    let repository = github_repository(origin).ok_or_else(|| Unreachable::NotGithub {
        origin: origin.to_owned(),
    })?;
    Ok((gh, repository))
}

/// Why the ruleset was not applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unapplied {
    /// gh exited non-zero. What it wrote is printed as it wrote it.
    Refused { call: String, ran: Ran },
    /// gh exited zero with an answer that is not the shape GitHub documents.
    Unreadable {
        call: String,
        problem: String,
        ran: Ran,
    },
    /// The default branch's workflow reports no job named [`REQUIRED_CHECK`], so a ruleset
    /// requiring that check would let no pull request merge (jahala/plotplot issue 33).
    Ungated {
        /// The gate as the default branch holds it.
        gate: Gate,
        /// `Ok(Some(id))` when the stem's ruleset already requires the check, which is that
        /// deadlock now; `Ok(None)` when it does not; `Err` with gh's word when the rulesets
        /// could not be read.
        deadlock: std::result::Result<Option<u64>, String>,
    },
}

/// One read, parsed, with the answer kept for a refusal to quote.
fn answer(gh: &dyn Gh, path: &str) -> std::result::Result<(Value, Ran), Unapplied> {
    let call = call_line("GET", path);
    let ran = gh.api("GET", path, None);
    if ran.code != 0 {
        return Err(Unapplied::Refused { call, ran });
    }
    match serde_json::from_str(&ran.stdout) {
        Ok(value) => Ok((value, ran)),
        Err(error) => Err(Unapplied::Unreadable {
            call,
            problem: one_line(&error.to_string()),
            ran,
        }),
    }
}

/// What `init` prints on stderr for a ruleset that was not applied.
///
/// For a call that failed: one line naming the call, then what gh wrote on stderr and on
/// stdout, as it wrote them. For a gate that does not report the check: one line naming the
/// branch, what it holds and the fix, and a second when the stem's ruleset already requires
/// the check, or when whether it does could not be read.
pub fn unapplied_text(unapplied: &Unapplied) -> String {
    let (head, ran) = match unapplied {
        Unapplied::Refused { call, ran } => (format!("{call} could not be applied:"), ran),
        Unapplied::Unreadable { call, problem, ran } => (
            format!(
                "{call} answered what the stem cannot read ({problem}), so nothing was applied:"
            ),
            ran,
        ),
        Unapplied::Ungated { gate, deadlock } => return ungated_text(gate, deadlock),
    };
    format!("{head}\n{}{}", verbatim(&ran.stderr), verbatim(&ran.stdout))
}

fn ungated_text(gate: &Gate, deadlock: &std::result::Result<Option<u64>, String>) -> String {
    let branch = &gate.branch;
    let mut text = format!(
        "{}; land the workflow on {branch} first, then run plotplot init --github again\n",
        gate.missing()
    );
    match deadlock {
        Ok(Some(id)) => text.push_str(&format!(
            "ruleset {id} already requires \"{REQUIRED_CHECK}\", so {branch} takes no merge \
             until that workflow lands\n"
        )),
        Ok(None) => {}
        Err(reason) => text.push_str(&format!(
            "whether ruleset \"{RULESET_NAME}\" already requires \"{REQUIRED_CHECK}\" could \
             not be read: {reason}\n"
        )),
    }
    text
}

/// A failed call as one line: gh's own first word, or the call and its exit when gh said
/// nothing; for an answer the stem could not read, the call and the problem.
fn reason(unapplied: &Unapplied) -> String {
    match unapplied {
        Unapplied::Refused { call, ran } => ran
            .first_line()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{call} exited {}", ran.code)),
        Unapplied::Unreadable { call, problem, .. } => {
            format!("{call} answered what the stem cannot read ({problem})")
        }
        Unapplied::Ungated { gate, .. } => gate.missing(),
    }
}

/// gh's words untouched, ending in a newline so the next line starts on its own.
fn verbatim(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_owned()
    } else {
        format!("{text}\n")
    }
}

/// What the platform half needs to know of a repository before it asks anything else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub default_branch: String,
    /// Whether anyone may read it, which is where GitHub blocks the gate's event without a
    /// policy ([`policy`]).
    pub public: bool,
}

/// The repository's default branch and whether it is public, read with
/// `GET repos/<owner>/<repo>`: the read `doctor --platform` and `init --github` both start
/// from.
///
/// # Errors
///
/// [`Unapplied`] naming the call when gh refused it or its answer names no default branch.
pub fn about(gh: &dyn Gh, repository: &Repository) -> std::result::Result<About, Unapplied> {
    let path = format!("repos/{}", repository.slug());
    let (about, ran) = answer(gh, &path)?;
    match about.get("default_branch").and_then(Value::as_str) {
        Some(branch) if !branch.is_empty() => Ok(About {
            default_branch: branch.to_owned(),
            public: about.get("private").and_then(Value::as_bool) == Some(false),
        }),
        _ => Err(Unapplied::Unreadable {
            call: call_line("GET", &path),
            problem: "it names no default_branch".to_owned(),
            ran,
        }),
    }
}

#[cfg(test)]
mod tests;
