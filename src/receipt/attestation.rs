//! The statement a receipt carries, as `docs/plans/receipts.md` shapes it: built from the
//! drafts and the evidence, and spelled as the note git holds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::files;
use crate::receipt::drafting::{Cost, Draft, DraftHarness, Friction, Sha256Digest};

/// The in-toto Attestation Framework's Statement v1, the shape the law picked over a receipt
/// schema of the garden's own.
pub const STATEMENT_TYPE: &str = "https://in-toto.io/Statement/v1";

/// The predicate this statement carries. Its JSON Schema is the contracts' to own; this
/// binary writes `docs/plans/receipts.md` §3's shape, key for key and in §3's order.
pub const PREDICATE_TYPE: &str = "https://plotplot.ai/receipt/v1";

/// What seals a receipt, as the predicate's `producer.name`.
pub const PRODUCER: &str = "plotplot";

/// The note's last line, which carries the digest of every byte above it.
pub const DIGEST_PREFIX: &str = "sha256: ";

/// The one host whose urls have a canonical short form the garden uses.
const GITHUB_HOST: &str = "github.com";

/// The judge whose SARIF a receipt carries, when the repository has it fetched.
pub(super) const WEEDER: &str = "weeder";

/// An in-toto Statement v1 about one commit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Statement {
    #[serde(rename = "_type")]
    pub statement_type: String,
    pub subject: Vec<Subject>,
    #[serde(rename = "predicateType")]
    pub predicate_type: String,
    pub predicate: Predicate,
}

/// What the statement is about: the repository by its canonical url, the change by its own
/// hashes, so verification needs the repository and nothing else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subject {
    pub name: String,
    pub digest: Digest,
}

/// The DigestSet in-toto already defines for git objects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Digest {
    pub git_commit: String,
    pub git_tree: String,
}

/// `docs/plans/receipts.md` §3, in §3's order: what produced the change, what it touched,
/// what verified it, what it cost.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Predicate {
    pub producer: Producer,
    pub created_at: String,
    /// The harness the folded drafts name, or `null` when this commit folded no draft.
    pub harness: Option<DraftHarness>,
    pub models: Option<Vec<String>>,
    pub principal: Option<String>,
    pub sessions: Vec<String>,
    /// The conductor and its node. No face of this binary fills it in; a run under a
    /// conductor is what a later slice writes, and what is read back here unchanged.
    pub conductor: Option<Value>,
    pub changed: Vec<String>,
    pub verification: Verification,
    pub cost: Cost,
    pub friction: Friction,
}

/// The tool that sealed, and its version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Producer {
    pub name: String,
    pub version: String,
}

/// What judged the change, as far as this repository can prove at seal time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verification {
    /// weeder's own log, digested and counted, or `null` when no pinned weeder answered.
    pub weeder: Option<WeederResult>,
    /// tend's stamps. The key keeps the v1 predicate's name for the tool, `tend2`, because
    /// receipts already sealed carry it; renaming it is a new predicate version.
    pub tend2: Vec<Stamp>,
    /// pleach's gates. Nothing in this binary knows them; a run under pleach is what fills
    /// this in, and what is read back here unchanged.
    pub pleach: Option<Value>,
    /// The commands run with their exit codes. A v0 draft counts tool calls by name and
    /// records no command and no exit code, so this list is empty until something that knows
    /// both writes a draft that carries them. An entry is never derived from a count.
    pub commands: Vec<CommandRun>,
}

/// weeder's answer over this commit: the log's digest and what it found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeederResult {
    pub sarif: Sha256Digest,
    pub block: usize,
    pub warn: usize,
}

/// One tend stamp this commit's diff added: which check, and the sha the verifier stamped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub check: String,
    pub sha: String,
}

/// One command a session ran, and what it exited with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandRun {
    pub command: String,
    pub exit: Option<i32>,
}

/// What the drafts of one commit add up to.
#[derive(Clone, Debug, PartialEq)]
pub struct Folded {
    pub harness: Option<DraftHarness>,
    pub models: Option<Vec<String>>,
    pub principal: Option<String>,
    pub sessions: Vec<String>,
    pub cost: Cost,
    pub friction: Friction,
}

/// The repository's canonical name for a subject, from the url `origin` is at.
///
/// A GitHub url in any of the forms git writes it — https, ssh, the scp-like short form,
/// with or without a user, a port or the `.git` suffix — becomes `github.com/<owner>/<repo>`,
/// so two clones of the same repository name the same subject. Every other url is the
/// subject exactly as the remote gives it: shortening a host whose layout the stem does not
/// know would invent an identity.
pub fn canonical_url(remote: &str) -> String {
    let url = remote.trim();
    let scheme_less = ["https://", "http://", "ssh://", "git://", "git+ssh://"]
        .into_iter()
        .find_map(|scheme| url.strip_prefix(scheme));

    // With a scheme the authority ends at the first slash; without one this is the scp-like
    // form `git@host:owner/repo`, whose authority ends at the first colon.
    let split = match scheme_less {
        Some(rest) => rest.split_once('/'),
        None => url.split_once(':'),
    };
    let Some((authority, path)) = split else {
        return url.to_owned();
    };

    let host = authority.rsplit_once('@').map_or(authority, |(_, it)| it);
    let host = host.split_once(':').map_or(host, |(it, _)| it);
    if !host.eq_ignore_ascii_case(GITHUB_HOST) {
        return url.to_owned();
    }

    let path = path.trim_start_matches('/').trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut segments = path.split('/');
    match (segments.next(), segments.next(), segments.next()) {
        (Some(owner), Some(repo), None) if !owner.is_empty() && !repo.is_empty() => {
            format!("{GITHUB_HOST}/{owner}/{repo}")
        }
        // Anything else under github.com is not one repository, so it keeps its own url.
        _ => url.to_owned(),
    }
}

/// Everything the drafts of one commit say, folded in the order they are given.
///
/// The rules are the plan's: what no draft supplies is `null` and never an estimate. A token
/// count is the sum only when every folded draft reports one, because a sum over the drafts
/// that happened to report is not the total it would be read as.
pub fn fold(drafts: &[Draft]) -> Folded {
    let first = drafts.first();

    let mut models: Vec<String> = Vec::new();
    let mut sessions: Vec<String> = Vec::new();
    let mut tool_calls: BTreeMap<String, u64> = BTreeMap::new();
    for draft in drafts {
        for model in &draft.models {
            if !models.contains(model) {
                models.push(model.clone());
            }
        }
        for session in &draft.sessions {
            if !sessions.contains(session) {
                sessions.push(session.clone());
            }
        }
        for (tool, count) in &draft.cost.tool_calls {
            let total = tool_calls.entry(tool.clone()).or_insert(0);
            *total = total.saturating_add(*count);
        }
    }

    Folded {
        harness: first.map(|draft| draft.harness.clone()),
        models: first.map(|_| models),
        principal: first.map(|draft| draft.principal.clone()),
        sessions,
        cost: Cost {
            input_tokens: summed(drafts, |cost| cost.input_tokens),
            output_tokens: summed(drafts, |cost| cost.output_tokens),
            // A session-end payload cannot say how long the session ran, so no draft carries
            // it and no sum of drafts invents it.
            wall_seconds: summed(drafts, |cost| cost.wall_seconds),
            tool_calls,
        },
        friction: Friction {
            summary: friction_summary(drafts),
        },
    }
}

/// One of the drafts' token counts, summed, and `None` unless every draft reported one.
fn summed(drafts: &[Draft], pick: fn(&Cost) -> Option<u64>) -> Option<u64> {
    if drafts.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    for draft in drafts {
        total = total.checked_add(pick(&draft.cost)?)?;
    }
    Some(total)
}

/// The digest over the drafts' friction summary digests, in the order they were folded.
///
/// One line per digest, so the same set in another order is another digest and a receipt
/// names the exact session summaries it stands on. `None` when no draft kept one.
fn friction_summary(drafts: &[Draft]) -> Option<Sha256Digest> {
    let digests: Vec<&str> = drafts
        .iter()
        .filter_map(|draft| draft.friction.summary.as_ref())
        .map(|digest| digest.sha256.as_str())
        .collect();
    if digests.is_empty() {
        return None;
    }
    Some(Sha256Digest {
        sha256: files::sha256(digests.join("\n") + "\n"),
    })
}

/// The statement for one commit, from everything already gathered. Pure over its arguments.
#[allow(clippy::too_many_arguments)]
pub fn statement(
    name: &str,
    commit: &str,
    tree: &str,
    created_at: &str,
    folded: Folded,
    changed: Vec<String>,
    verification: Verification,
) -> Statement {
    Statement {
        statement_type: STATEMENT_TYPE.to_owned(),
        subject: vec![Subject {
            name: name.to_owned(),
            digest: Digest {
                git_commit: commit.to_owned(),
                git_tree: tree.to_owned(),
            },
        }],
        predicate_type: PREDICATE_TYPE.to_owned(),
        predicate: Predicate {
            producer: Producer {
                name: PRODUCER.to_owned(),
                version: crate::VERSION.to_owned(),
            },
            created_at: created_at.to_owned(),
            harness: folded.harness,
            models: folded.models,
            principal: folded.principal,
            sessions: folded.sessions,
            conductor: None,
            changed,
            verification,
            cost: folded.cost,
            friction: folded.friction,
        },
    }
}

/// The note's bytes: the statement, then one line carrying the sha256 of everything above.
///
/// # Errors
///
/// [`Error::Json`] when the statement cannot be serialized.
pub fn note_text(statement: &Statement) -> Result<String> {
    let json = serde_json::to_string_pretty(statement)
        .map_err(|source| Error::Json { path: None, source })?;
    let bytes = format!("{json}\n");
    let digest = files::sha256(bytes.as_bytes());
    Ok(format!("{bytes}{DIGEST_PREFIX}{digest}\n"))
}

/// A note split into the bytes that were hashed and the digest the note claims for them.
///
/// The statement's bytes are everything up to and including the newline before the last
/// line, which is what `sed '$d'` leaves and what [`note_text`] hashed.
pub fn split_note(note: &str) -> Option<(&str, &str)> {
    let body = note.strip_suffix('\n').unwrap_or(note);
    let break_at = body.rfind('\n')?;
    let digest = body[break_at + 1..].strip_prefix(DIGEST_PREFIX)?;
    Some((&note[..=break_at], digest))
}

/// Whether two statements differ only in the moment they were sealed.
///
/// `createdAt` moves every time the clock is read, so it cannot be part of the question
/// "does this commit already carry this receipt".
pub fn same_but_for_the_moment(existing: &Statement, fresh: &Statement) -> bool {
    let mut fresh = fresh.clone();
    fresh.predicate.created_at = existing.predicate.created_at.clone();
    &fresh == existing
}
