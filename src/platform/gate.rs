//! The pull request gate as the default branch holds it: which jobs its workflow declares, and
//! whether one of them reports the check the ruleset requires.

use crate::platform::gh::{Gh, raw_line};
use crate::platform::{REQUIRED_CHECK, Repository, Unapplied};

/// One job the pull request gate declares: its key under `jobs:`, and the name it reports its
/// check under, which is what a ruleset requires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub key: String,
    pub name: String,
}

/// The jobs a workflow declares, read without a YAML parser.
///
/// After a line that is exactly `jobs:`, a line of two spaces, a key of letters, digits, `-`
/// and `_`, and a colon starts a job; a line of four spaces, `name: ` and some text under it
/// is the name that job reports, trimmed, with a pair of surrounding single or double quotes
/// removed. A job with no `name:` reports its key, which is what GitHub does. A line with no
/// indent ends the section; blank lines and comments do not.
///
/// That is enough because the file is one the stem itself writes ([`crate::init::gate::workflow`]).
/// A hand-edited workflow that hides its job's name from this reader (a flow mapping, a
/// comment after the key, a name folded onto the next line) is a workflow the doctor reports
/// as naming no `garden` job, which is the honest reading: the stem cannot tell that the check
/// is reported, so it does not say so.
pub fn gate_jobs(workflow: &str) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();
    let mut inside = false;
    // Whether the job being read has met its `name:` line; the first one is its name.
    let mut named = false;
    for line in workflow.lines() {
        if !inside {
            inside = line == "jobs:";
            continue;
        }
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            break;
        }
        if let Some(key) = job_key(line) {
            jobs.push(Job {
                key: key.to_owned(),
                name: key.to_owned(),
            });
            named = false;
        } else if let Some(text) = line.strip_prefix("    name: ")
            && let Some(job) = jobs.last_mut()
            && !named
        {
            let name = unquote(text.trim());
            if !name.is_empty() {
                job.name = name.to_owned();
            }
            named = true;
        }
    }
    jobs
}

/// The key a line of two spaces, a job id and a colon declares, and nothing else.
fn job_key(line: &str) -> Option<&str> {
    let key = line.strip_prefix("  ")?.strip_suffix(':')?;
    let id = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    id.then_some(key)
}

/// `text` without one pair of surrounding single or double quotes.
fn unquote(text: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(text)
}

/// Whether any of `jobs` reports `check`.
pub fn reports(jobs: &[Job], check: &str) -> bool {
    jobs.iter().any(|job| job.name == check)
}

/// The pull request gate as the default branch holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    /// The default branch.
    pub branch: String,
    /// The jobs its workflow declares, or `None` when the branch holds no workflow.
    pub jobs: Option<Vec<Job>>,
}

impl Gate {
    /// Whether the workflow on the branch reports `check`.
    pub fn reports(&self, check: &str) -> bool {
        self.jobs
            .as_deref()
            .is_some_and(|jobs| reports(jobs, check))
    }

    /// What the branch holds in place of a job reporting [`REQUIRED_CHECK`], as one clause:
    /// no workflow, or the jobs it declares and the names they report.
    pub fn missing(&self) -> String {
        let branch = &self.branch;
        let file = crate::layout::WORKFLOW;
        let Some(jobs) = &self.jobs else {
            return format!("{branch} has no {file}");
        };
        let found = if jobs.is_empty() {
            "none".to_owned()
        } else {
            jobs.iter()
                .map(|job| {
                    if job.name == job.key {
                        job.key.clone()
                    } else {
                        format!("{}, reported as \"{}\"", job.key, job.name)
                    }
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        format!("{branch}'s {file} names no job \"{REQUIRED_CHECK}\" (jobs: {found})")
    }
}

/// Where the contents endpoint serves the gate's workflow as `branch` holds it.
pub fn workflow_path(repository: &Repository, branch: &str) -> String {
    format!(
        "repos/{}/contents/{}?ref={}",
        repository.slug(),
        crate::layout::WORKFLOW,
        branch_query(branch)
    )
}

/// A branch name as a query value: what [`branch_segment`] escapes, and the two characters git
/// allows in a branch name that a query would read as something else.
pub fn branch_query(branch: &str) -> String {
    branch_segment(branch)
        .replace('&', "%26")
        .replace('+', "%2B")
}

/// The gate's workflow as `branch` holds it, read raw: its text, or `None` when the branch
/// holds no such file (gh's first line carries 404, or the answer is empty).
///
/// # Errors
///
/// [`Unapplied::Refused`] with gh's words when the read failed for any other reason.
pub fn workflow_on(
    gh: &dyn Gh,
    repository: &Repository,
    branch: &str,
) -> std::result::Result<Option<String>, Unapplied> {
    let path = workflow_path(repository, branch);
    let ran = gh.raw(&path);
    if ran.code != 0 {
        if ran.first_line().is_some_and(|line| line.contains("404")) {
            return Ok(None);
        }
        return Err(Unapplied::Refused {
            call: raw_line(&path),
            ran,
        });
    }
    if ran.stdout.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(ran.stdout))
}

/// The pull request gate as `branch` holds it, with one read-only call.
///
/// # Errors
///
/// [`Unapplied`] naming the call that could not be made or read.
pub fn read_gate(
    gh: &dyn Gh,
    repository: &Repository,
    branch: &str,
) -> std::result::Result<Gate, Unapplied> {
    let jobs = workflow_on(gh, repository, branch)?.map(|text| gate_jobs(&text));
    Ok(Gate {
        branch: branch.to_owned(),
        jobs,
    })
}

/// A branch name as a path segment: the two characters git allows in a branch name that a
/// url would read as something else are escaped, and the rest is left as it is.
pub fn branch_segment(branch: &str) -> String {
    branch.replace('%', "%25").replace('#', "%23")
}
